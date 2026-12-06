//! nc [-w seconds] [-i file] [-o file] host port | nc -l port: a TCP connection (connecting, or waiting for one). What is piped in is sent, what comes back is printed until the other side
//! closes or is silent for the -w time (default 5 s). One connection, no typing interactively.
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
    let mut listen = false;
    let (mut infile, mut outfile): (Option<String>, Option<String>) = (None, None);
    let mut rest = Vec::new();
    let mut it = args.iter().skip(1);
    while let Some(a) = it.next() {
        if a == "-w" { wait = it.next().and_then(|v| v.parse().ok()).unwrap_or(5).min(3600); }
        else if a == "-l" { listen = true; }
        else if a == "-i" { infile = it.next().cloned(); }
        else if a == "-o" { outfile = it.next().cloned(); }
        else { rest.push(a); }
    }
    let mut fs = nova_rt::fs::UefiFs::new();
    // pipes and the console carry text only: -i and -o move raw bytes from and to files
    let input = match &infile {
        Some(name) => match nova_fs::read_file(&mut fs, name, 64 << 20) { Ok(b) => b, Err(e) => { println!("nc: {}: {:?}", name, e); return 1 } },
        None => stdin(),
    };
    let c = if listen {
        let Some(Ok(port)) = rest.first().map(|p| p.parse::<u16>()) else { println!("usage: nc -l [-w seconds] [-i file] [-o file] port"); return 2 };
        let Some(s) = online("nc") else { return 1 };
        let l = match Listener::bind(s, port) { Ok(l) => l, Err(e) => { println!("nc: port {}: {}", port, err_text(e)); return 1 } };
        println!("listening on port {} (waiting up to 60 s)", port);
        match l.accept(60_000) { Some(c) => c, None => { println!("nc: nobody connected"); return 1 } }
    } else {
        let (Some(host), Some(Ok(port))) = (rest.first(), rest.get(1).map(|p| p.parse::<u16>())) else { println!("usage: nc [-w seconds] [-i file] [-o file] host port | nc -l [-w seconds] [-i file] [-o file] port"); return 2 };
        let Some((s, ip)) = target("nc", host) else { return 1 };
        match Tcp::connect(s, ip, port) { Ok(c) => c, Err(e) => { println!("nc: {} port {}: {}", host, port, err_text(e)); return 1 } }
    };
    if let Err(e) = c.send_all(&input) { println!("nc: {}", err_text(e)); return 1; }
    let mut buf = [0u8; 4096];
    let mut got = Vec::new();
    let status = loop {
        match c.recv(&mut buf, wait * 1000) {
            Ok(0) | Err(NET_TIMEOUT) => break 0,
            Ok(n) => if outfile.is_some() { got.extend_from_slice(&buf[..n]) } else { nova_rt::print!("{}", String::from_utf8_lossy(&buf[..n])) },
            Err(e) => { println!("nc: {}", err_text(e)); break 1; }
        }
    };
    if let Some(name) = outfile {
        match nova_fs::write_file(&mut fs, &name, &got) { Ok(()) => println!("saved {} ({} bytes)", name, got.len()), Err(e) => { println!("nc: cannot write {}: {:?}", name, e); return 1 } }
        nova_fs::Fs::rescan(&mut fs);
    }
    status
}

netutils::tool!(main);
