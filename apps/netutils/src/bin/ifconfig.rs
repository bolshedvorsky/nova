//! ifconfig [up | down]: the interface, as Unix shows it.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use netutils::*;
use nova_net::{Ip, Mac};
use nova_rt::println;

fn main(args: &[String]) -> usize {
    match args.get(1).map(|a| a.as_str()) {
        None => {}
        Some("up") => { if online("ifconfig").is_none() { return 1; } }
        Some("down") => { if let Some(s) = loaded() { unsafe { (s.down)() } } }
        Some(_) => { println!("usage: ifconfig [up | down]"); return 2; }
    }
    let Some(st) = loaded().map(status).filter(|st| st.up != 0) else { println!("net0: <DOWN>"); return 0 };
    let broadcast = Ip((Ip(st.ip).to_u32() | !Ip(st.mask).to_u32()).to_be_bytes());
    println!("net0: <UP,BROADCAST>  mtu 1500");
    println!("    ether {}", Mac(st.mac));
    println!("    inet {}  netmask {}  broadcast {}", Ip(st.ip), Ip(st.mask), broadcast);
    println!("    gateway {}  nameserver {}", Ip(st.router), Ip(st.dns));
    println!("    RX frames {}  errors {}", st.rx, st.rx_bad);
    println!("    TX frames {}", st.tx);
    0
}

netutils::tool!(main);
