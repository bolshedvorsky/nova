//! ntpdate [server]: ask a time server (default pool.ntp.org) for the time. Query only: the clock is not set.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use netutils::*;
use nova_net::sntp;
use nova_rt::println;

fn main(args: &[String]) -> usize {
    let server = args.get(1).map(|a| a.as_str()).unwrap_or("pool.ntp.org");
    let Some((s, ip)) = target("ntpdate", server) else { return 1 };
    let req = sntp::request();
    let mut reply = [0u8; 128];
    let n = unsafe { (s.udp)(ip.to_u32(), sntp::PORT, req.as_ptr(), req.len(), reply.as_mut_ptr(), reply.len(), 5000) };
    if n < 0 { println!("ntpdate: {}: {}", server, err_text(n)); return 1; }
    let Some(t) = sntp::unix_time(&reply[..n as usize]) else { println!("ntpdate: {}: not a time", server); return 1 };
    let (y, mo, d, h, mi, sec) = sntp::civil(t);
    println!("{}-{:02}-{:02} {:02}:{:02}:{:02} UTC from {} ({})", y, mo, d, h, mi, sec, server, ip);
    0
}

netutils::tool!(main);
