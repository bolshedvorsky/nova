//! traceroute host: the routers on the way, found with echo requests of growing lifetime.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use netutils::*;
use nova_net::Ip;
use nova_rt::println;
use nova_sys::net::*;

fn main(args: &[String]) -> usize {
    let Some(host) = args.get(1) else { println!("usage: traceroute host"); return 2 };
    let Some((s, ip)) = target("traceroute", host) else { return 1 };
    println!("traceroute to {} ({}), 30 hops max", host, ip);
    for ttl in 1..=30u32 {
        let (mut from, mut rtt) = (0u32, 0u32);
        let r = unsafe { (s.probe)(ip.to_u32(), ttl, ttl as u16, 2000, &mut from, &mut rtt) };
        nova_rt::svc::checkpoint();
        match r {
            PROBE_REPLY | PROBE_TIME_EXCEEDED | PROBE_UNREACHABLE => {
                println!("{:>2}  {}  {} ms{}", ttl, Ip(from.to_be_bytes()), rtt, if r == PROBE_UNREACHABLE { "  unreachable" } else { "" });
                if r != PROBE_TIME_EXCEEDED { return (r != PROBE_REPLY) as usize; }
            }
            NET_TIMEOUT => println!("{:>2}  *", ttl),
            e => { println!("traceroute: {}", err_text(e)); return 1; }
        }
    }
    1
}

netutils::tool!(main);
