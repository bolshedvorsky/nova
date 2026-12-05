//! host name: the IPv4 addresses of a name.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use netutils::*;
use nova_rt::println;

fn main(args: &[String]) -> usize {
    let Some(name) = args.get(1) else { println!("usage: host name"); return 2 };
    let Some(s) = online("host") else { return 1 };
    match resolve(s, name) {
        Ok(a) => { for ip in a { println!("{} has address {}", name, ip); } 0 }
        Err(e) => { println!("host: {}: {}", name, e); 1 }
    }
}

netutils::tool!(main);
