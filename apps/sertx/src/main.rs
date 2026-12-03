//! sertx: send the piped text out of the first serial port (and print it), so that the machine running the VM can read
//! what happens inside as it happens. `echo hello | sertx`. Used by the smoke test (scripts/smoke.py).
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use nova_rt::{nova_main, print, println};

fn main(_: &[String]) -> usize {
    let Some(s) = nova_rt::services().filter(|s| s.version >= 6) else { println!("sertx: needs Nova"); return 1 };
    let (mut text, mut buf) = (Vec::new(), [0u8; 512]);
    loop {
        // SAFETY: read_stdin copies at most `max` bytes into `buf`.
        let n = unsafe { (s.read_stdin)(text.len() as u64, buf.as_mut_ptr(), buf.len() as u64) };
        if n <= 0 { break; }
        text.extend_from_slice(&buf[..n as usize]);
    }
    print!("{}", String::from_utf8_lossy(&text));
    let Some(port) = nova_rt::devices::serial_ports().into_iter().next() else { println!("sertx: no serial port"); return 1 };
    if port.take_over() != 0 { return 1; }
    let mut rest = &text[..];
    let mut tries = 0;
    while !rest.is_empty() && tries < 500 {
        match port.write(rest) { Ok(n) if n > 0 => rest = &rest[n.min(rest.len())..], _ => tries += 1 }
    }
    usize::from(!rest.is_empty())
}

nova_main!(main);
