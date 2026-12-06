//! wget [-O file] url: fetch over HTTP (not HTTPS). `-O -` prints it.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use netutils::*;
use nova_fs::{Fs, OpenMode};
use nova_net::http;
use nova_rt::println;

/// Largest download: it is kept in memory and written at the end.
const MAX: usize = 32 << 20;

fn main(args: &[String]) -> usize {
    let (mut out, mut url) = (None, None);
    let mut it = args.iter().skip(1);
    while let Some(a) = it.next() {
        if a == "-O" { out = it.next().cloned(); } else { url = Some(a.clone()); }
    }
    let Some(mut address) = url else { println!("usage: wget [-O file] http://host[:port]/path"); return 2 };
    let Some(s) = online("wget") else { return 1 };
    for _ in 0..5 {
        let Some(u) = http::url(&address) else { println!("wget: {}: only http:// addresses", address); return 1 };
        let ip = match resolve(s, &u.host) { Ok(a) => a[0], Err(e) => { println!("wget: {}: {}", u.host, e); return 1 } };
        println!("connecting to {} ({}) port {}", u.host, ip, u.port);
        let c = match Tcp::connect(s, ip, u.port) { Ok(c) => c, Err(e) => { println!("wget: connecting: {}", err_text(e)); return 1 } };
        if let Err(e) = c.send_all(u.request().as_bytes()) { println!("wget: sending the request: {}", err_text(e)); return 1; }
        let mut data = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            match c.recv(&mut buf, 15_000) {
                Ok(0) => break,
                Ok(n) => data.extend_from_slice(&buf[..n]),
                Err(e) => { println!("wget: receiving, after {} bytes: {}", data.len(), err_text(e)); return 1; }
            }
            if data.len() > MAX { println!("wget: larger than {} MB", MAX >> 20); return 1; }
        }
        let Some(head) = http::head(&data) else { println!("wget: not an HTTP answer"); return 1 };
        if let (301 | 302 | 303 | 307 | 308, Some(to)) = (head.status, &head.location) {
            println!("{} moved to {}", head.status, to);
            address = if to.starts_with('/') { alloc::format!("http://{}:{}{}", u.host, u.port, to) } else { to.clone() };
            continue;
        }
        if head.status != 200 { println!("wget: server answered {}", head.status); return 1; }
        let body = &data[head.body_at..];
        if head.length.is_some_and(|l| (body.len() as u64) < l) { println!("wget: the connection closed early"); return 1; }
        let name = out.unwrap_or_else(|| String::from(u.file_name()));
        if name == "-" { nova_rt::print!("{}", String::from_utf8_lossy(body)); return 0; }
        let mut fs = nova_rt::fs::UefiFs::new();
        let written = (|| {
            let fd = fs.open(&name, OpenMode::Truncate)?;
            let mut left = body;
            while !left.is_empty() { let n = fs.write(fd, left)?; if n == 0 { return Err(nova_fs::FsError::NoSpace); } left = &left[n..]; }
            fs.close(fd)
        })();
        fs.rescan();
        return match written {
            Ok(()) => { println!("saved {} ({} bytes)", name, body.len()); nova_rt::log::write("app", 3, &alloc::format!("wget: {} bytes to {}", body.len(), name)); 0 }
            Err(e) => { println!("wget: cannot write {}: {:?}", name, e); 1 }
        };
    }
    println!("wget: too many redirections");
    1
}

netutils::tool!(main);
