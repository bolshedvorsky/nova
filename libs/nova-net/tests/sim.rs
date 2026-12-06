//! The stack against a simulated network: a router at 10.0.2.2 that is also the DHCP server and answers ARP and pings
//! (for itself and for "the internet" behind it), with a clock that moves 1 ms per receive call. Frames can be lost.
use nova_net::dhcp;
use nova_net::stack::Incoming;
use nova_net::wire::*;
use nova_net::{Link, NetError, Stack};
use std::collections::VecDeque;

const ME: Mac = Mac([0x52, 0x54, 0, 0x12, 0x34, 0x56]);
const ROUTER_MAC: Mac = Mac([0x52, 0x55, 10, 0, 2, 2]);
const ROUTER: Ip = Ip([10, 0, 2, 2]);
const OFFERED: Ip = Ip([10, 0, 2, 15]);

#[derive(Default)]
struct Sim {
    now: u64,
    inbox: VecDeque<(u64, Vec<u8>)>,   // (deliver at, frame)
    sent: Vec<Vec<u8>>,
    drop_sends: usize,                 // lose this many of our next frames
    nak: bool,
    silent: bool,                      // nobody answers anything
    internet: Vec<Ip>,                 // addresses behind the router that answer pings
    latency: u64,
}

impl Sim {
    fn new() -> Sim { Sim { latency: 3, internet: vec![Ip([1, 1, 1, 1])], ..Default::default() } }
    fn reply(&mut self, frame: Vec<u8>) { self.inbox.push_back((self.now + self.latency, frame)); }
    fn dhcp_reply(&mut self, req: &dhcp::Message, kind: u8) {
        let mut b = dhcp::client_message(kind, req.xid, req.chaddr, None, Some(ROUTER));
        b[0] = 2;                                                     // BOOTREPLY
        b[16..20].copy_from_slice(&OFFERED.0);                        // yiaddr
        // options after the message type and server id: mask, router, DNS, lease (the client's own options are overwritten)
        let opts = [1, 4, 255, 255, 255, 0, 3, 4, 10, 0, 2, 2, 6, 8, 10, 0, 2, 3, 8, 8, 8, 8, 51, 4, 0, 1, 0x51, 0x80, 255];
        b[249..249 + opts.len()].copy_from_slice(&opts);
        let udp = udp_datagram(ROUTER, Ip::BROADCAST, 67, 68, &b);
        self.reply(eth_frame(Mac::BROADCAST, ROUTER_MAC, ETH_IPV4, &ipv4_packet(ROUTER, Ip::BROADCAST, PROTO_UDP, 1, &udp)));
    }
}

impl Link for Sim {
    fn mac(&self) -> Mac { ME }
    fn now_ms(&mut self) -> u64 { self.now }
    fn recv(&mut self, buf: &mut [u8]) -> Option<usize> {
        self.now += 1;
        if self.inbox.front().is_some_and(|f| f.0 <= self.now) {
            let (_, f) = self.inbox.pop_front().unwrap();
            buf[..f.len()].copy_from_slice(&f);
            return Some(f.len());
        }
        None
    }
    fn send(&mut self, f: &[u8]) -> bool {
        assert!(f.len() >= 60, "frames are padded");
        self.sent.push(f.to_vec());
        if self.drop_sends > 0 { self.drop_sends -= 1; return true; }
        if self.silent { return true; }
        let e = parse_eth(f).expect("an Ethernet frame");
        assert_eq!(e.src, ME);
        match e.ethertype {
            ETH_ARP => {
                let a = parse_arp(e.payload).expect("ARP");
                if a.op == ARP_REQUEST && a.tpa == ROUTER {
                    assert_eq!(e.dst, Mac::BROADCAST);
                    let r = Arp { op: ARP_REPLY, sha: ROUTER_MAC, spa: ROUTER, tha: a.sha, tpa: a.spa };
                    self.reply(eth_frame(a.sha, ROUTER_MAC, ETH_ARP, &r.encode()));
                }
            }
            ETH_IPV4 => {
                let ip = parse_ipv4(e.payload).expect("a valid IPv4 packet");
                if ip.proto == PROTO_UDP {
                    let u = parse_udp(&ip).expect("a valid UDP datagram");
                    assert_eq!((u.src_port, u.dst_port, ip.src, ip.dst), (68, 67, Ip::ZERO, Ip::BROADCAST));
                    let m = dhcp::parse(u.payload).expect("DHCP");
                    match m.kind {
                        dhcp::DISCOVER => self.dhcp_reply(&m, dhcp::OFFER),
                        dhcp::REQUEST => { assert_eq!(m.requested, Some(OFFERED)); let k = if self.nak { dhcp::NAK } else { dhcp::ACK }; self.dhcp_reply(&m, k) }
                        _ => panic!("unexpected DHCP message {}", m.kind),
                    }
                } else if ip.proto == PROTO_ICMP {
                    let i = parse_icmp(ip.payload).expect("a valid ICMP message");
                    if i.kind == ICMP_ECHO_REQUEST && ip.dst != ROUTER && !ip.dst.same_net(ROUTER, Ip([255, 255, 255, 0])) {
                        assert_eq!(e.dst, ROUTER_MAC, "pings beyond the subnet go through the router");
                    }
                    if i.kind == ICMP_ECHO_REQUEST && (ip.dst == ROUTER || self.internet.contains(&ip.dst)) {
                        let r = icmp_echo(ICMP_ECHO_REPLY, i.id, i.seq, i.data);
                        self.reply(eth_frame(ME, ROUTER_MAC, ETH_IPV4, &ipv4_packet(ip.dst, ip.src, PROTO_ICMP, 5, &r)));
                    }
                }
            }
            t => panic!("unexpected ethertype {t:x}"),
        }
        true
    }
}

fn configured() -> Stack<Sim> {
    let mut s = Stack::new(Sim::new());
    s.dhcp(0x1234, 5000).expect("a lease");
    s
}

#[test]
fn dhcp_gets_a_lease() {
    let mut s = Stack::new(Sim::new());
    let l = s.dhcp(42, 5000).unwrap();
    assert_eq!(l.ip, OFFERED);
    assert_eq!(l.mask, Ip([255, 255, 255, 0]));
    assert_eq!(l.router, Some(ROUTER));
    assert_eq!(l.dns, vec![Ip([10, 0, 2, 3]), Ip([8, 8, 8, 8])]);
    assert_eq!((l.server, l.lease_secs), (ROUTER, 86400));
    assert_eq!(s.ip(), OFFERED);
    assert_eq!(s.link.sent.len(), 2, "one DISCOVER, one REQUEST");
    assert!(s.link.now < 100);
}

#[test]
fn dhcp_retries_lost_messages() {
    let mut sim = Sim::new();
    sim.drop_sends = 2;                       // the first DISCOVER and the next one are lost
    let mut s = Stack::new(sim);
    assert!(s.dhcp(7, 10_000).is_ok());
    assert_eq!(s.link.sent.len(), 4);
    assert!(s.link.now >= 2000, "retried once a second");
}

#[test]
fn dhcp_nak_and_timeout() {
    let mut sim = Sim::new(); sim.nak = true;
    assert_eq!(Stack::new(sim).dhcp(1, 5000), Err(NetError::Refused));
    let mut sim = Sim::new(); sim.silent = true;
    let mut s = Stack::new(sim);
    assert_eq!(s.dhcp(1, 3000), Err(NetError::Timeout));
    assert_eq!(s.link.now, 3000);
    assert_eq!(s.link.sent.len(), 3, "DISCOVER at 0, 1000 and 2000 ms");
    assert!(s.lease.is_none());
}

#[test]
fn dhcp_ignores_other_transactions() {
    let mut sim = Sim::new();
    // an OFFER for another client's transaction arrives first
    let other = dhcp::parse(&dhcp::client_message(dhcp::DISCOVER, 999, Mac([2, 2, 2, 2, 2, 2]), None, None)).unwrap();
    sim.dhcp_reply(&other, dhcp::OFFER);
    let mut s = Stack::new(sim);
    assert_eq!(s.dhcp(5, 5000).unwrap().ip, OFFERED);
}

#[test]
fn ping_the_router_and_beyond() {
    let mut s = configured();
    let rtt = s.ping(ROUTER, 77, 1, 2000).unwrap();
    assert!(rtt >= 3 && rtt < 10, "rtt {rtt}");
    assert_eq!(s.arp_cache(), &[(ROUTER, ROUTER_MAC)]);
    let arps = s.link.sent.iter().filter(|f| parse_eth(f).unwrap().ethertype == ETH_ARP).count();
    assert_eq!(s.ping(Ip([1, 1, 1, 1]), 77, 2, 2000).map(|_| ()), Ok(()));
    assert_eq!(s.link.sent.iter().filter(|f| parse_eth(f).unwrap().ethertype == ETH_ARP).count(), arps, "the router's address is cached");
    // our echo request carries the usual 32 bytes
    let last = s.link.sent.last().unwrap();
    let ip = parse_ipv4(parse_eth(last).unwrap().payload).unwrap();
    assert_eq!((ip.src, ip.dst, ip.ttl), (OFFERED, Ip([1, 1, 1, 1]), 64));
    assert_eq!(&parse_icmp(ip.payload).unwrap().data[..4], b"abcd");
}

#[test]
fn ping_errors() {
    let mut s = Stack::new(Sim::new());
    assert_eq!(s.ping(ROUTER, 1, 1, 1000), Err(NetError::NotConfigured));
    let mut s = configured();
    let t0 = s.link.now;
    assert_eq!(s.ping(Ip([9, 9, 9, 9]), 1, 1, 1500), Err(NetError::Timeout), "nobody answers 9.9.9.9");
    assert_eq!(s.link.now - t0, 1500);
    let mut s = configured();
    s.link.silent = true;
    assert_eq!(s.ping(Ip([10, 0, 2, 99]), 1, 1, 2500), Err(NetError::Timeout), "a neighbour that does not answer ARP");
    assert_eq!(s.link.sent.iter().filter(|f| parse_eth(f).unwrap().ethertype == ETH_ARP).count(), 3);
}

#[test]
fn answers_arp_and_ping_for_its_address() {
    let mut s = configured();
    let n = s.link.sent.len();
    let peer = Mac([2, 0, 0, 0, 0, 9]);
    let peer_ip = Ip([10, 0, 2, 9]);
    // who has 10.0.2.15?
    let q = Arp { op: ARP_REQUEST, sha: peer, spa: peer_ip, tha: Mac::ZERO, tpa: OFFERED };
    assert!(matches!(s.handle(&eth_frame(Mac::BROADCAST, peer, ETH_ARP, &q.encode())), Incoming::Arp(_)));
    let r = &s.link.sent[n];
    let e = parse_eth(r).unwrap();
    assert_eq!((e.dst, e.ethertype), (peer, ETH_ARP));
    assert_eq!(parse_arp(e.payload).unwrap(), Arp { op: ARP_REPLY, sha: ME, spa: OFFERED, tha: peer, tpa: peer_ip });
    assert!(s.arp_cache().contains(&(peer_ip, peer)), "the asker is learned");
    // a request for someone else is not answered and not learned
    let q2 = Arp { op: ARP_REQUEST, sha: Mac([2, 0, 0, 0, 0, 8]), spa: Ip([10, 0, 2, 8]), tha: Mac::ZERO, tpa: Ip([10, 0, 2, 7]) };
    s.handle(&eth_frame(Mac::BROADCAST, Mac([2, 0, 0, 0, 0, 8]), ETH_ARP, &q2.encode()));
    assert_eq!(s.link.sent.len(), n + 1);
    assert!(!s.arp_cache().iter().any(|e| e.0 == Ip([10, 0, 2, 8])));
    // ping us
    let echo = icmp_echo(ICMP_ECHO_REQUEST, 5, 6, b"xyz");
    s.handle(&eth_frame(ME, peer, ETH_IPV4, &ipv4_packet(peer_ip, OFFERED, PROTO_ICMP, 1, &echo)));
    let e = parse_eth(&s.link.sent[n + 1]).unwrap();
    let ip = parse_ipv4(e.payload).unwrap();
    let i = parse_icmp(ip.payload).unwrap();
    assert_eq!((e.dst, ip.src, ip.dst, i.kind, i.id, i.seq, i.data), (peer, OFFERED, peer_ip, ICMP_ECHO_REPLY, 5, 6, &b"xyz"[..]));
    assert_eq!((s.stats.arp_answered, s.stats.echo_answered), (1, 1));
    // frames for another station and garbage are ignored
    s.handle(&eth_frame(Mac([2, 0, 0, 0, 0, 1]), peer, ETH_IPV4, &ipv4_packet(peer_ip, OFFERED, PROTO_ICMP, 1, &echo)));
    s.handle(&[1, 2, 3]);
    let mut bad = eth_frame(ME, peer, ETH_IPV4, &ipv4_packet(peer_ip, OFFERED, PROTO_ICMP, 1, &echo)); bad[20] ^= 0xff;
    s.handle(&bad);
    assert_eq!(s.link.sent.len(), n + 2);
    assert_eq!(s.stats.rx_bad, 2);
}

#[test]
fn renew_after_half_the_lease() {
    let mut s = configured();
    assert!(!s.renew_due());
    s.link.now += 43_199_000;
    assert!(!s.renew_due());
    s.link.now += 1000;
    assert!(s.renew_due(), "T1 = half of 86400 s");
    let n = s.link.sent.len();
    assert_eq!(s.renew(9, 2000).map(|l| l.ip), Ok(OFFERED));
    assert!(!s.renew_due(), "the lease starts again");
    let m = dhcp::parse(parse_udp(&parse_ipv4(parse_eth(&s.link.sent[n]).unwrap().payload).unwrap()).unwrap().payload).unwrap();
    assert_eq!((m.kind, m.requested, m.server_id), (dhcp::REQUEST, Some(OFFERED), None), "no DISCOVER, no server id");
    assert_eq!(s.link.sent.len(), n + 1);
    s.link.nak = true;
    assert_eq!(s.renew(10, 2000), Err(NetError::Refused));
    assert!(s.lease.is_none(), "a refused renewal drops the address");
    assert_eq!(s.renew(11, 2000), Err(NetError::NotConfigured));
}

#[test]
fn next_hop() {
    let s = configured();
    assert_eq!(s.next_hop(Ip([10, 0, 2, 3])), Ok(Ip([10, 0, 2, 3])));
    assert_eq!(s.next_hop(Ip([8, 8, 8, 8])), Ok(ROUTER));
    assert_eq!(Stack::new(Sim::new()).next_hop(ROUTER), Err(NetError::NotConfigured));
}

#[test]
fn the_lease_is_renewed_in_the_background_without_waiting() {
    let mut s = configured();
    s.link.now += 43_200_000;
    assert!(s.renew_due());
    let n = s.link.sent.len();
    assert_eq!(s.background(100), None, "the request goes out, nobody has answered yet");
    assert_eq!(s.link.sent.len(), n + 1);
    assert!(s.renew_due(), "still the old lease");
    let mut event = None;
    for _ in 0..20 { if let Some(e) = s.background(101) { event = Some(e); break; } }
    assert_eq!(event, Some(nova_net::stack::LeaseEvent::Renewed));
    assert!(!s.renew_due());
    assert_eq!(s.link.sent.len(), n + 1, "one request was enough");
    assert_eq!(s.background(102), None);
}

#[test]
fn background_renewal_repeats_gives_up_and_tries_again_later() {
    let mut s = configured();
    s.link.silent = true;
    s.link.now += 43_200_000;
    let n = s.link.sent.len();
    let mut events = Vec::new();
    for _ in 0..40_000 { s.link.now += 5; if let Some(e) = s.background(7) { events.push(e); } }
    assert!(events.contains(&nova_net::stack::LeaseEvent::GaveUp), "{:?}", events);
    assert!(s.link.sent.len() > n + 3, "asked again with growing gaps: {}", s.link.sent.len() - n);
    assert!(s.lease.is_some(), "the address is kept while the lease runs");
    s.link.silent = false;
    s.link.now += 61_000;
    let mut e = None;
    for _ in 0..50 { e = e.or(s.background(8)); }
    assert_eq!(e, Some(nova_net::stack::LeaseEvent::Renewed));
}

#[test]
fn background_renewal_refused_drops_the_address() {
    let mut s = configured();
    s.link.now += 43_200_000;
    s.link.nak = true;
    let mut e = None;
    for _ in 0..20 { e = e.or(s.background(9)); }
    assert_eq!(e, Some(nova_net::stack::LeaseEvent::Dropped));
    assert!(s.lease.is_none());
}
