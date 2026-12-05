//! netcat [-w seconds] host port: a TCP connection. What is piped in is sent, what comes back is printed until the other side\n//! closes or is silent for the -w time (default 5 s). No listening, no typing interactively.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use netutils::*;
use nova_rt::println;
use nova_sys::net::NET_TIMEOUT;

fn stdin() -> Vec<u8> {
    let (mut all, mut buf) = (Vec::new(), [0u8; 4096]);
    let Some(s) = nova_rt::services().filter(|s| s.version >= 6) else { return all };
    loop {
        // SAFETY: read_stdin copies at most `max` bytes into `buf`.
        let n = unsafe { (s.read_stdin)(all.len() as u64, buf.as_mut_ptr(), buf.len() as u64) };
        if n <= 0 { return all; }
        all.extend_from_slice(&buf[..n as usize]);
    }
}

fn main(args: &[String]) -> usize {
    let mut wait = 5u64;
    let mut rest = Vec::new();
    let mut it = args.iter().skip(1);
    while let Some(a) = it.next() {
        if a == "-w" { wait = it.next().and_then(|v| v.parse().ok()).unwrap_or(5).min(3600); } else { rest.push(a); }
    }
    let (Some(host), Some(Ok(port))) = (rest.first(), rest.get(1).map(|p| p.parse::<u16>())) else { println!("usage: netcat [-w seconds] host port"); return 2 };
    let input = stdin();
    let Some((s, ip)) = target("netcat", host) else { return 1 };
    let c = match Tcp::connect(s, ip, port) { Ok(c) => c, Err(e) => { println!("netcat: {} port {}: {}", host, port, err_text(e)); return 1 } };
    if let Err(e) = c.send_all(&input) { println!("netcat: {}", err_text(e)); return 1; }
    let mut buf = [0u8; 4096];
    loop {
        match c.recv(&mut buf, wait * 1000) {
            Ok(0) | Err(NET_TIMEOUT) => return 0,
            Ok(n) => nova_rt::print!("{}", String::from_utf8_lossy(&buf[..n])),
            Err(e) => { println!("netcat: {}", err_text(e)); return 1; }
        }
    }
}

netutils::tool!(main);
