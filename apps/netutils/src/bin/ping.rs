//! ping [-c count] host
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use netutils::*;
use nova_rt::println;
use nova_sys::net::NET_OK;

fn main(args: &[String]) -> usize {
    let mut count = 4u16;
    let mut host = None;
    let mut it = args.iter().skip(1);
    while let Some(a) = it.next() {
        if a == "-c" { match it.next().and_then(|v| v.parse().ok()).filter(|&n| n > 0) { Some(n) => count = n, None => host = None } }
        else { host = Some(a); }
    }
    let Some(host) = host else { println!("usage: ping [-c count] host"); return 2 };
    let Some((s, ip)) = target("ping", host) else { return 1 };
    println!("PING {} ({})", host, ip);
    let (mut got, mut min, mut max, mut sum) = (0u32, u32::MAX, 0u32, 0u32);
    for seq in 1..=count {
        let t0 = nova_rt::ms();
        let mut rtt = 0u32;
        match unsafe { (s.ping)(ip.to_u32(), seq, 2000, &mut rtt) } {
            NET_OK => { got += 1; min = min.min(rtt); max = max.max(rtt); sum += rtt; println!("reply from {}: seq={} time={} ms", ip, seq, rtt); }
            e => println!("seq={}: {}", seq, err_text(e)),
        }
        if seq < count { pause((t0 + 1000).saturating_sub(nova_rt::ms())); }
    }
    println!("--- {} ping statistics ---", host);
    println!("{} packets sent, {} received, {}% loss", count, got, (count as u32 - got) * 100 / count as u32);
    if got > 0 { println!("round trip min/avg/max = {}/{}/{} ms", min, sum / got, max); 0 } else { 1 }
}

netutils::tool!(main);
