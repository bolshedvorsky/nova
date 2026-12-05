//! net: Nova's first network program (docs/NETWORK.md).
//!   net                     list the network devices the firmware offers
//!   net dhcp                get an address
//!   net ping [a.b.c.d] [n]  get an address, then ping (default: the router, 4 times)
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use nova_net::{Ip, Link, Mac, NetError, Stack};
use nova_rt::net::{net_devices, NetDevice};
use nova_rt::{nova_main, println};

/// The firmware device as a link for the stack.
struct Snp { dev: NetDevice, mac: Mac }
impl Link for Snp {
    fn mac(&self) -> Mac { self.mac }
    fn send(&mut self, frame: &[u8]) -> bool { self.dev.send(frame) == nova_rt::sys::SUCCESS }
    fn recv(&mut self, buf: &mut [u8]) -> Option<usize> { self.dev.recv(buf).ok() }
    fn now_ms(&mut self) -> u64 { nova_rt::ms() }
}

fn log(msg: &str) { nova_rt::log::write("app", 3, msg); }

fn state_name(s: u32) -> &'static str { match s { 0 => "stopped", 1 => "started", 2 => "initialized", _ => "?" } }

/// The NICs (not the copies on the firmware stack's child handles) and how many handles were left out; when there are
/// none, start the firmware's drivers on every handle and look again.
fn devices() -> (alloc::vec::Vec<NetDevice>, usize) {
    let mut d = net_devices();
    if d.is_empty() { nova_rt::devices::connect_all(); d = net_devices(); }
    let all = d.len();
    let nics: alloc::vec::Vec<NetDevice> = d.into_iter().filter(|n| nova_net::device::is_nic(&n.path())).collect();
    let left = all - nics.len();
    (nics, left)
}

fn list() -> usize {
    let (devs, left) = devices();
    if devs.is_empty() { println!("net: no network device (the firmware offers no Simple Network Protocol)"); return 1; }
    for (i, d) in devs.iter().enumerate() {
        let Some(n) = d.info() else { println!("net{}: no mode information", i); continue };
        let media = if !n.media_present_supported { "unknown" } else if n.media_present { "connected" } else { "no cable" };
        println!("net{}: mac {}  {}  link {}  mtu {}  [{}]", i, Mac(n.mac), state_name(n.state), media, n.max_packet, nova_net::device::describe(&d.path()));
    }
    if left > 0 { println!("({} more handle(s) of the firmware's own network stack on the same device)", left); }
    0
}

fn err_text(e: NetError) -> &'static str {
    match e { NetError::Link => "the device refused to send", NetError::Timeout => "no answer", NetError::Refused => "refused by the server",
              NetError::NotConfigured => "no address" }
}

/// Take the first device, bring it up and get an address.
fn configure() -> Result<Stack<Snp>, usize> {
    let Some(mut dev) = devices().0.into_iter().next() else { println!("net: no network device"); return Err(1) };
    let st = dev.take();
    if st != nova_rt::sys::SUCCESS { println!("net: could not open the device alone (0x{:x}); sharing it with the firmware", st); }
    let st = dev.up();
    if st != nova_rt::sys::SUCCESS { println!("net: the device did not start (0x{:x})", st); return Err(1); }
    let Some(info) = dev.info() else { println!("net: no mode information"); return Err(1) };
    let mac = Mac(info.mac);
    let mut stack = Stack::new(Snp { dev, mac });
    let m = info.mac;
    let xid = (nova_rt::ms() as u32).wrapping_mul(2654435761) ^ u32::from_be_bytes([m[2], m[3], m[4], m[5]]);
    println!("net0: {}, asking for an address...", mac);
    match stack.dhcp(xid, 10_000) {
        Ok(lease) => {
            for l in lease.lines() { println!("  {}", l); }
            log(&alloc::format!("net: dhcp {} via {}", lease.ip, lease.server));
            Ok(stack)
        }
        Err(e) => { println!("net: dhcp: {}", err_text(e)); log("net: dhcp failed"); Err(1) }
    }
}

fn ping(args: &[String]) -> usize {
    let given = match args.get(2) {
        Some(a) => match Ip::parse(a) { Some(ip) => Some(ip), None => { println!("net ping: not an address: {}", a); return 2; } },
        None => None,
    };
    let mut stack = match configure() { Ok(s) => s, Err(e) => return e };
    let target = match given.or(stack.lease.as_ref().and_then(|l| l.router)) {
        Some(ip) => ip,
        None => { println!("net ping: no router to ping"); return 2; }
    };
    let count: u16 = args.get(3).and_then(|c| c.parse().ok()).unwrap_or(4);
    let id = (nova_rt::ms() as u16) | 1;
    let mut ok = 0;
    for seq in 1..=count {
        let t0 = nova_rt::ms();
        match stack.ping(target, id, seq, 2000) {
            Ok(ms) => { ok += 1; println!("reply from {}: seq {} time {} ms", target, seq, ms); }
            Err(e) => println!("{}: seq {}: {}", target, seq, err_text(e)),
        }
        while nova_rt::ms() < t0 + 1000 { stack.poll(); }   // one per second, answering ARP and pings meanwhile
    }
    let s = stack.stats;
    println!("{} sent, {} answered; frames in {} out {}", count, ok, s.rx, s.tx);
    log(&alloc::format!("net: ping {} {}/{}", target, ok, count));
    if ok > 0 { 0 } else { 1 }
}

fn main(args: &[String]) -> usize {
    match args.get(1).map(|s| s.as_str()) {
        None | Some("list") => list(),
        Some("dhcp") => match configure() { Ok(_) => 0, Err(e) => e },
        Some("ping") => ping(args),
        Some(_) => { println!("usage: net [list | dhcp | ping [a.b.c.d] [count]]"); 2 }
    }
}

nova_main!(main);
