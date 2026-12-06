//! netstat: connections and interface counters.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use netutils::*;
use nova_net::Ip;
use nova_rt::println;
use nova_sys::net::NetConn;

fn main(_args: &[String]) -> usize {
    let Some(s) = loaded() else { println!("netstat: the network service is not loaded"); return 1 };
    let st = status(s);
    println!("Proto Local                 Foreign               State        Recv-Q");
    let mut c = NetConn::default();
    let mut i = 0;
    loop {
        match unsafe { (s.tcp_info)(i, &mut c) } {
            1 => {
                let state = match c.state { 1 => "SYN_SENT", 2 => "ESTABLISHED", 3 => "CLOSE_WAIT", 5 => "SYN_RECV", 6 => "LISTEN", _ => "RESET" };
                let foreign = if c.state == 6 { String::from("*:*") } else { alloc::format!("{}:{}", Ip(c.peer), c.peer_port) };
                println!("tcp   {:<21} {:<21} {:<12} {}", alloc::format!("{}:{}", Ip(st.ip), c.port), foreign, state, c.queued);
            }
            0 => {}
            _ => break,
        }
        i += 1;
    }
    println!("net0: {} frames in ({} bad), {} out; answered {} ARP, {} ping", st.rx, st.rx_bad, st.tx, st.arp_answered, st.echo_answered);
    0
}

netutils::tool!(main);
