//! net: the user's side of the network service (`/bin/netd`, resident; docs/NETWORK.md).
//!   net                     the interface: address, router, lease, counters (or the devices when it is down)
//!   net up | dhcp           load the service if needed and get an address
//!   net down                give the address up and the device back to the firmware
//!   net ping [a.b.c.d] [n]  ping (default: the router, 4 times); brings the interface up first when it is down
//!   net devices             the network devices the firmware offers
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use nova_net::{Ip, Mac};
use nova_rt::net::net_devices;
use nova_rt::{nova_main, println};
use nova_sys::net::*;

fn state_name(s: u32) -> &'static str { match s { 0 => "stopped", 1 => "started", 2 => "initialized", _ => "?" } }

fn devices() -> usize {
    let mut devs = net_devices();
    if devs.is_empty() { nova_rt::devices::connect_all(); devs = net_devices(); }
    if devs.is_empty() { println!("net: no network device (the firmware offers no Simple Network Protocol)"); return 1; }
    let mut shown = 0;
    for d in devs.iter() {
        let path = d.path();
        if !nova_net::device::is_nic(&path) { continue; }
        let Some(n) = d.info() else { continue };
        let media = if !n.media_present_supported { "unknown" } else if n.media_present { "connected" } else { "no cable" };
        println!("net{}: mac {}  {}  link {}  mtu {}  [{}]", shown, Mac(n.mac), state_name(n.state), media, n.max_packet, nova_net::device::describe(&path));
        shown += 1;
    }
    if devs.len() > shown { println!("({} more handle(s) of the firmware's own network stack on the same device)", devs.len() - shown); }
    0
}

/// The resident service, loading `/bin/netd` first when `load`.
fn service(load: bool) -> Option<&'static NetService> {
    let find = || nova_rt::svc::service_lookup(NET_SERVICE).filter(|s| s.1 >= NET_SERVICE_VERSION)
        // SAFETY: the table is a static of the resident netd image, registered under this name by netd only.
        .map(|s| unsafe { &*(s.0 as *const NetService) });
    if let Some(s) = find() { return Some(s); }
    if !load { return None; }
    match nova_rt::svc::spawn("/bin/netd.efi", "netd", None, None, false) {
        Ok((0, _)) => {}
        Ok((st, _)) => { println!("net: the network service did not load (status {})", st); return None; }
        Err(e) => { println!("net: cannot start /bin/netd.efi ({})", e); return None; }
    }
    let s = find();
    if s.is_none() { println!("net: the network service registered nothing (is the kernel older than services 9?)"); }
    s
}

fn err_text(e: i32) -> &'static str {
    match e {
        NET_NO_DEVICE => "no network device", NET_DEVICE => "the device did not start", NET_TIMEOUT => "no answer",
        NET_REFUSED => "refused by the DHCP server", NET_DOWN => "the interface is down", NET_LINK => "the device refused to send",
        -7 => "the service is busy", _ => "failed",
    }
}

fn status_of(s: &NetService) -> NetStatus {
    let mut st = NetStatus::default();
    unsafe { (s.status)(&mut st) };
    st
}

fn show(st: &NetStatus) {
    if st.up == 0 { println!("net0: down"); return; }
    let dns = if st.dns == [0; 4] { String::from("none") } else { alloc::format!("{}", Ip(st.dns)) };
    println!("net0: {}  address {}/{}  router {}  dns {}", Mac(st.mac), Ip(st.ip), Ip(st.mask).prefix_len(), Ip(st.router), dns);
    println!("  lease {} s from {}, {} s ago", st.lease_secs, Ip(st.server), st.lease_age_secs);
    println!("  frames in {} (bad {}) out {}; answered {} ARP, {} ping; {} background rounds", st.rx, st.rx_bad, st.tx, st.arp_answered, st.echo_answered, st.idle_rounds);
}

fn up(s: &NetService) -> usize {
    println!("net0: asking for an address...");
    let r = unsafe { (s.up)(10_000) };
    if r != NET_OK { println!("net: {}", err_text(r)); return 1; }
    show(&status_of(s));
    0
}

fn ping(args: &[String]) -> usize {
    let given = match args.get(2) {
        Some(a) => match Ip::parse(a) { Some(ip) => Some(ip), None => { println!("net ping: not an address: {}", a); return 2; } },
        None => None,
    };
    let count: u16 = match args.get(3) { Some(c) => match c.parse() { Ok(n) if n > 0 => n, _ => { println!("net ping: not a count: {}", c); return 2; } }, None => 4 };
    let Some(s) = service(true) else { return 1 };
    if status_of(s).up == 0 && up(s) != 0 { return 1; }
    let st = status_of(s);
    let target = match given.or((st.router != [0; 4]).then_some(Ip(st.router))) { Some(ip) => ip, None => { println!("net ping: no router to ping"); return 2; } };
    let mut ok = 0;
    for seq in 1..=count {
        let t0 = nova_rt::ms();
        let mut rtt = 0u32;
        match unsafe { (s.ping)(u32::from_be_bytes(target.0), seq, 2000, &mut rtt) } {
            NET_OK => { ok += 1; println!("reply from {}: seq {} time {} ms", target, seq, rtt); }
            e => println!("{}: seq {}: {}", target, seq, err_text(e)),
        }
        if seq < count { while nova_rt::ms() < t0 + 1000 { nova_rt::sleep_ms(10); } }   // one a second
    }
    println!("{} sent, {} answered", count, ok);
    nova_rt::log::write("app", 3, &alloc::format!("net: ping {} {}/{}", target, ok, count));
    if ok > 0 { 0 } else { 1 }
}

fn main(args: &[String]) -> usize {
    match args.get(1).map(|s| s.as_str()) {
        None | Some("status") => match service(false) {
            Some(s) => { let st = status_of(s); show(&st); if st.up == 0 { devices(); } 0 }
            None => { println!("net: the network service is not loaded (net up)"); devices() }
        },
        Some("up") | Some("dhcp") => match service(true) { Some(s) => up(s), None => 1 },
        Some("down") => { if let Some(s) = service(false) { unsafe { (s.down)() }; } println!("net0: down"); 0 }
        Some("ping") => ping(args),
        Some("devices") => devices(),
        Some(_) => { println!("usage: net [status | up | down | ping [a.b.c.d] [count] | devices]"); 2 }
    }
}

nova_main!(main);
