//! arp: the neighbours whose hardware address is known.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use netutils::*;
use nova_net::{Ip, Mac};
use nova_rt::println;

fn main(_args: &[String]) -> usize {
    let Some(s) = loaded() else { println!("arp: the network service is not loaded"); return 1 };
    println!("Address           HWaddress          Iface");
    let (mut ip, mut mac) = ([0u8; 4], [0u8; 6]);
    let mut i = 0;
    while unsafe { (s.arp)(i, &mut ip, &mut mac) } == 1 {
        println!("{:<17} {:<18} net0", alloc::format!("{}", Ip(ip)), alloc::format!("{}", Mac(mac)));
        i += 1;
    }
    0
}

netutils::tool!(main);
