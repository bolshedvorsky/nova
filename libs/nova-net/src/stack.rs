//! The stack: one interface over a [`Link`], polled by the caller. Every blocking operation (DHCP, ARP, ping) loops on
//! [`Stack::poll`], which also does the stack's own duties: learn and answer ARP, answer pings to our address.
use crate::dhcp::{self, Lease};
use crate::wire::*;
use alloc::vec;
use alloc::vec::Vec;

/// Whole Ethernet frames in and out (no CRC), and a millisecond clock.
pub trait Link {
    fn mac(&self) -> Mac;
    /// Send one frame; false when the device refused it.
    fn send(&mut self, frame: &[u8]) -> bool;
    /// One received frame into `buf` (its length), None when nothing is waiting.
    fn recv(&mut self, buf: &mut [u8]) -> Option<usize>;
    fn now_ms(&mut self) -> u64;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NetError {
    /// The device refused to send.
    Link,
    Timeout,
    /// The DHCP server refused our request.
    Refused,
    /// No address yet (run DHCP first).
    NotConfigured,
    /// The connection was reset (or is gone).
    Reset,
    /// Every connection is in use.
    NoSocket,
    /// The port is already listened on.
    InUse,
}

/// What answered a TTL probe.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Probe { Reply, TimeExceeded, Unreachable }

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Stats { pub rx: u64, pub tx: u64, pub rx_bad: u64, pub arp_answered: u64, pub echo_answered: u64 }

/// A frame the stack did not consume itself, already parsed down to IPv4 when it is one.
pub enum Incoming { Arp(Arp), Icmp { src: Ip, kind: u8, id: u16, seq: u16 }, Udp { src: Ip, src_port: u16, dst_port: u16, payload: Vec<u8> },
    /// An ICMP error about an echo request of ours (its identifier and sequence number).
    IcmpError { src: Ip, kind: u8, id: u16, seq: u16 }, Other }

pub struct Stack<L: Link> {
    pub link: L,
    pub mac: Mac,
    pub lease: Option<Lease>,
    /// When the lease was granted (the link's clock).
    pub lease_at: u64,
    pub stats: Stats,
    arp: Vec<(Ip, Mac)>,
    pub conns: Vec<Option<crate::tcp::Conn>>,
    pub listeners: Vec<Option<crate::tcp::Listener>>,
    /// The connection the last TCP segment was for (the caller clears it): whose traffic that frame was.
    pub touched: Option<usize>,
    ip_id: u16,
    buf: Vec<u8>,
    /// A renewal in progress that does not block (`background`): its transaction, when to ask again, how often it did.
    renewal: Option<Renewal>,
    /// Not before this time (the link's clock) is a new renewal started.
    renew_after: u64,
    /// How often `tcp_send` went back and sent again what the peer had not acknowledged in time.
    pub tcp_resends: u64,
}

struct Renewal { xid: u32, next: u64, tries: u32 }

/// What the background work did to the lease.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LeaseEvent { Renewed, Dropped, GaveUp }

/// Renewal requests before it waits a minute (a router that is gone is asked again and again, slowly).
const RENEW_TRIES: u32 = 6;

/// How often unanswered DHCP and ARP requests are sent again.
const RETRY_MS: u64 = 1000;

impl<L: Link> Stack<L> {
    pub fn new(link: L) -> Stack<L> {
        let mac = link.mac();
        Stack { link, mac, lease: None, lease_at: 0, stats: Stats::default(), arp: Vec::new(), conns: Vec::new(), listeners: Vec::new(), touched: None, ip_id: 1, buf: vec![0u8; 2048], renewal: None, renew_after: 0, tcp_resends: 0 }
    }

    pub fn ip(&self) -> Ip { self.lease.as_ref().map(|l| l.ip).unwrap_or(Ip::ZERO) }
    /// The ARP cache, oldest first.
    pub fn arp_cache(&self) -> &[(Ip, Mac)] { &self.arp }

    fn send(&mut self, dst: Mac, ethertype: u16, payload: &[u8]) -> Result<(), NetError> {
        let f = eth_frame(dst, self.mac, ethertype, payload);
        if !self.link.send(&f) { return Err(NetError::Link); }
        self.stats.tx += 1;
        Ok(())
    }
    pub(crate) fn send_ip(&mut self, dst_mac: Mac, src: Ip, dst: Ip, proto: u8, payload: &[u8]) -> Result<(), NetError> {
        let p = ipv4_packet(src, dst, proto, self.ip_id, payload);
        self.ip_id = self.ip_id.wrapping_add(1);
        self.send(dst_mac, ETH_IPV4, &p)
    }
    /// An IPv4 packet to `dst` by way of its next hop.
    pub(crate) fn send_to(&mut self, dst: Ip, proto: u8, ttl: u8, payload: &[u8], arp_timeout_ms: u64) -> Result<(), NetError> {
        let hop = self.next_hop(dst)?;
        let mac = self.resolve(hop, arp_timeout_ms)?;
        let p = ipv4_packet_ttl(self.ip(), dst, proto, self.ip_id, ttl, payload);
        self.ip_id = self.ip_id.wrapping_add(1);
        self.send(mac, ETH_IPV4, &p)
    }
    pub(crate) fn learn_neighbour(&mut self, ip: Ip, mac: Mac) { self.learn(ip, mac); }
    fn learn(&mut self, ip: Ip, mac: Mac) {
        if ip == Ip::ZERO { return; }
        self.arp.retain(|e| e.0 != ip);
        if self.arp.len() >= 64 { self.arp.remove(0); }
        self.arp.push((ip, mac));
    }

    /// Receive and handle one frame. None when nothing was waiting.
    pub fn poll(&mut self) -> Option<Incoming> {
        let mut buf = core::mem::take(&mut self.buf);
        let r = self.link.recv(&mut buf).map(|n| self.handle(&buf[..n.min(buf.len())]));
        self.buf = buf;
        r
    }

    /// Handle one received frame (the stack's own duties) and say what it was.
    pub fn handle(&mut self, frame: &[u8]) -> Incoming {
        self.stats.rx += 1;
        let Some(eth) = parse_eth(frame) else { self.stats.rx_bad += 1; return Incoming::Other };
        if eth.dst != self.mac && eth.dst != Mac::BROADCAST { return Incoming::Other; }
        let me = self.ip();
        match eth.ethertype {
            ETH_ARP => {
                let Some(a) = parse_arp(eth.payload) else { self.stats.rx_bad += 1; return Incoming::Other };
                // RFC 826: update an entry we have, add one when the request is for us
                if a.tpa == me && me != Ip::ZERO || self.arp.iter().any(|e| e.0 == a.spa) { self.learn(a.spa, a.sha); }
                if a.op == ARP_REQUEST && a.tpa == me && me != Ip::ZERO {
                    let r = Arp { op: ARP_REPLY, sha: self.mac, spa: me, tha: a.sha, tpa: a.spa };
                    if self.send(a.sha, ETH_ARP, &r.encode()).is_ok() { self.stats.arp_answered += 1; }
                }
                Incoming::Arp(a)
            }
            ETH_IPV4 => {
                let Some(ip) = parse_ipv4(eth.payload) else { self.stats.rx_bad += 1; return Incoming::Other };
                let for_us = ip.dst == me && me != Ip::ZERO;
                match ip.proto {
                    PROTO_ICMP if for_us => {
                        let Some(i) = parse_icmp(ip.payload) else { self.stats.rx_bad += 1; return Incoming::Other };
                        if i.kind == ICMP_TIME_EXCEEDED || i.kind == ICMP_UNREACHABLE {
                            // the error quotes our packet: its header and at least the first 8 bytes of what it carried
                            let q = i.data;
                            let ihl = q.first().map_or(0, |b| (b & 0x0f) as usize * 4);
                            if ihl >= 20 && q.len() >= ihl + 8 && q[9] == PROTO_ICMP && q[ihl] == ICMP_ECHO_REQUEST {
                                let be = |k: usize| u16::from_be_bytes([q[ihl + k], q[ihl + k + 1]]);
                                return Incoming::IcmpError { src: ip.src, kind: i.kind, id: be(4), seq: be(6) };
                            }
                        }
                        if i.kind == ICMP_ECHO_REQUEST {
                            let reply = icmp_echo(ICMP_ECHO_REPLY, i.id, i.seq, i.data);
                            if self.send_ip(eth.src, me, ip.src, PROTO_ICMP, &reply).is_ok() { self.stats.echo_answered += 1; }
                        }
                        Incoming::Icmp { src: ip.src, kind: i.kind, id: i.id, seq: i.seq }
                    }
                    crate::tcp::PROTO_TCP if for_us => { self.tcp_input(eth.src, ip.src, ip.payload); Incoming::Other }
                    PROTO_UDP if for_us || ip.dst == Ip::BROADCAST || me == Ip::ZERO => {
                        let Some(u) = parse_udp(&ip) else { self.stats.rx_bad += 1; return Incoming::Other };
                        Incoming::Udp { src: ip.src, src_port: u.src_port, dst_port: u.dst_port, payload: u.payload.to_vec() }
                    }
                    _ => Incoming::Other,
                }
            }
            _ => Incoming::Other,
        }
    }

    // ------------------------------------------------------------ DHCP
    fn dhcp_exchange(&mut self, msg: &[u8], xid: u32, want: u8, deadline: u64) -> Result<dhcp::Message, NetError> {
        let mut next = 0;
        loop {
            let now = self.link.now_ms();
            if now >= deadline { return Err(NetError::Timeout); }
            if now >= next {
                let udp = udp_datagram(Ip::ZERO, Ip::BROADCAST, dhcp::CLIENT_PORT, dhcp::SERVER_PORT, msg);
                self.send_ip(Mac::BROADCAST, Ip::ZERO, Ip::BROADCAST, PROTO_UDP, &udp)?;
                next = now + RETRY_MS;
            }
            if let Some(Incoming::Udp { src_port: dhcp::SERVER_PORT, dst_port: dhcp::CLIENT_PORT, payload, .. }) = self.poll() {
                let Some(m) = dhcp::parse(&payload) else { continue };
                if m.op != 2 || m.xid != xid || m.chaddr != self.mac { continue; }
                if m.kind == want { return Ok(m); }
                if m.kind == dhcp::NAK { return Err(NetError::Refused); }
            }
        }
    }

    /// Get an address: DISCOVER, OFFER, REQUEST, ACK. `xid` should differ between runs.
    pub fn dhcp(&mut self, xid: u32, timeout_ms: u64) -> Result<Lease, NetError> {
        let deadline = self.link.now_ms() + timeout_ms;
        let discover = dhcp::client_message(dhcp::DISCOVER, xid, self.mac, None, None);
        let offer = self.dhcp_exchange(&discover, xid, dhcp::OFFER, deadline)?;
        let server = offer.server_id.unwrap_or(offer.siaddr);
        let request = dhcp::client_message(dhcp::REQUEST, xid, self.mac, Some(offer.yiaddr), Some(server));
        let ack = self.dhcp_exchange(&request, xid, dhcp::ACK, deadline)?;
        Ok(self.take_lease(&ack))
    }

    fn take_lease(&mut self, ack: &dhcp::Message) -> Lease {
        let lease = dhcp::lease_from(ack);
        self.lease = Some(lease.clone());
        self.lease_at = self.link.now_ms();
        lease
    }

    /// Half the lease has passed (RFC 2131 T1): time to renew. Never for a lease without a length.
    pub fn renew_due(&mut self) -> bool {
        let Some(l) = self.lease.as_ref() else { return false };
        l.lease_secs != 0 && self.link.now_ms().saturating_sub(self.lease_at) >= l.lease_secs as u64 * 500
    }

    /// Ask for the address we have again (a REQUEST without DISCOVER, as after a reboot: RFC 2131 4.3.2). A refusal
    /// drops the address.
    pub fn renew(&mut self, xid: u32, timeout_ms: u64) -> Result<Lease, NetError> {
        let ip = self.lease.as_ref().ok_or(NetError::NotConfigured)?.ip;
        let deadline = self.link.now_ms() + timeout_ms;
        let request = dhcp::client_message(dhcp::REQUEST, xid, self.mac, Some(ip), None);
        match self.dhcp_exchange(&request, xid, dhcp::ACK, deadline) {
            Ok(ack) => Ok(self.take_lease(&ack)),
            Err(NetError::Refused) => { self.lease = None; Err(NetError::Refused) }
            Err(e) => Err(e),
        }
    }

    /// The work that never waits, for the idle hook: handle what has arrived (up to 32 frames), and keep the lease: at
    /// half its time a renewal is sent, repeated with growing gaps, until the server answers (ACK: a new lease, NAK: the
    /// address is gone). `xid` should differ between calls.
    pub fn background(&mut self, xid: u32) -> Option<LeaseEvent> {
        let mut event = None;
        for _ in 0..32 {
            match self.poll() {
                None => break,
                Some(Incoming::Udp { src_port: dhcp::SERVER_PORT, dst_port: dhcp::CLIENT_PORT, payload, .. }) => {
                    if let Some(e) = self.renewal_reply(&payload) { event = Some(e); }
                }
                Some(_) => {}
            }
        }
        match (self.renewal_tick(xid), event) { (Some(e), _) | (None, Some(e)) => Some(e), _ => None }
    }

    pub fn renewal_reply(&mut self, payload: &[u8]) -> Option<LeaseEvent> {
        let r = self.renewal.as_ref()?;
        let m = dhcp::parse(payload)?;
        if m.op != 2 || m.xid != r.xid || m.chaddr != self.mac { return None; }
        match m.kind {
            dhcp::ACK => { self.take_lease(&m); self.renewal = None; Some(LeaseEvent::Renewed) }
            dhcp::NAK => { self.lease = None; self.renewal = None; Some(LeaseEvent::Dropped) }
            _ => None,
        }
    }

    pub fn renewal_tick(&mut self, xid: u32) -> Option<LeaseEvent> {
        let ip = self.lease.as_ref()?.ip;
        let now = self.link.now_ms();
        let start = self.renewal.is_none() && now >= self.renew_after && self.renew_due();
        let x = match &mut self.renewal {
            Some(r) if now >= r.next => {
                r.tries += 1;
                if r.tries > RENEW_TRIES { self.renewal = None; self.renew_after = now + 60_000; return Some(LeaseEvent::GaveUp); }
                r.next = now + RETRY_MS * (1 << r.tries.min(4));
                r.xid
            }
            Some(_) => return None,
            None if start => { self.renewal = Some(Renewal { xid, next: now + RETRY_MS, tries: 0 }); xid }
            None => return None,
        };
        let request = dhcp::client_message(dhcp::REQUEST, x, self.mac, Some(ip), None);
        let udp = udp_datagram(Ip::ZERO, Ip::BROADCAST, dhcp::CLIENT_PORT, dhcp::SERVER_PORT, &request);
        let _ = self.send_ip(Mac::BROADCAST, Ip::ZERO, Ip::BROADCAST, PROTO_UDP, &udp);
        None
    }

    // ------------------------------------------------------------ ARP and ping
    /// Where a packet for `dst` goes first: `dst` itself on our subnet, else the router.
    pub fn next_hop(&self, dst: Ip) -> Result<Ip, NetError> {
        let l = self.lease.as_ref().ok_or(NetError::NotConfigured)?;
        if dst == Ip::BROADCAST || dst.same_net(l.ip, l.mask) { Ok(dst) } else { l.router.ok_or(NetError::NotConfigured) }
    }

    /// The hardware address of a neighbour (from the cache, else by asking).
    pub fn resolve(&mut self, ip: Ip, timeout_ms: u64) -> Result<Mac, NetError> {
        if ip == Ip::BROADCAST { return Ok(Mac::BROADCAST); }
        if let Some(e) = self.arp.iter().find(|e| e.0 == ip) { return Ok(e.1); }
        let me = self.ip();
        if me == Ip::ZERO { return Err(NetError::NotConfigured); }
        let deadline = self.link.now_ms() + timeout_ms;
        let mut next = 0;
        loop {
            let now = self.link.now_ms();
            if now >= deadline { return Err(NetError::Timeout); }
            if now >= next {
                let a = Arp { op: ARP_REQUEST, sha: self.mac, spa: me, tha: Mac::ZERO, tpa: ip };
                self.send(Mac::BROADCAST, ETH_ARP, &a.encode())?;
                next = now + RETRY_MS;
            }
            if let Some(Incoming::Arp(a)) = self.poll() {
                if a.op == ARP_REPLY && a.spa == ip { self.learn(a.spa, a.sha); return Ok(a.sha); }
            }
        }
    }

    /// Send `request` to `dst:port` from `from_port` and return the first reply from there, asking again once a second.
    pub fn udp_exchange(&mut self, dst: Ip, port: u16, from_port: u16, request: &[u8], timeout_ms: u64) -> Result<Vec<u8>, NetError> {
        let datagram = udp_datagram(self.ip(), dst, from_port, port, request);
        let deadline = self.link.now_ms() + timeout_ms;
        let mut next = 0;
        loop {
            let now = self.link.now_ms();
            if now >= deadline { return Err(NetError::Timeout); }
            if now >= next { self.send_to(dst, PROTO_UDP, 64, &datagram, timeout_ms)?; next = now + RETRY_MS; }
            if let Some(Incoming::Udp { src, src_port, dst_port, payload }) = self.poll() {
                if src == dst && src_port == port && dst_port == from_port { return Ok(payload); }
            }
        }
    }

    /// An echo request that lives for `ttl` hops: who answered, how, and after how long (traceroute).
    pub fn probe(&mut self, dst: Ip, ttl: u8, id: u16, seq: u16, timeout_ms: u64) -> Result<(Ip, Probe, u64), NetError> {
        let sent = self.link.now_ms();
        self.send_to(dst, PROTO_ICMP, ttl, &icmp_echo(ICMP_ECHO_REQUEST, id, seq, b"nova traceroute"), timeout_ms)?;
        loop {
            if self.link.now_ms() >= sent + timeout_ms { return Err(NetError::Timeout); }
            let found = match self.poll() {
                Some(Incoming::Icmp { src, kind: ICMP_ECHO_REPLY, id: i, seq: s }) if i == id && s == seq => Some((src, Probe::Reply)),
                Some(Incoming::IcmpError { src, kind, id: i, seq: s }) if i == id && s == seq =>
                    Some((src, if kind == ICMP_TIME_EXCEEDED { Probe::TimeExceeded } else { Probe::Unreachable })),
                _ => None,
            };
            if let Some((from, p)) = found { return Ok((from, p, self.link.now_ms() - sent)); }
        }
    }

    /// One echo request to `dst`; the round trip in milliseconds.
    pub fn ping(&mut self, dst: Ip, id: u16, seq: u16, timeout_ms: u64) -> Result<u64, NetError> {
        let start = self.link.now_ms();
        let hop = self.next_hop(dst)?;
        let mac = self.resolve(hop, timeout_ms)?;
        let mut data = [0u8; 32];
        for (i, b) in data.iter_mut().enumerate() { *b = b'a' + (i % 23) as u8; }   // the usual payload, as other systems send
        let me = self.ip();
        let sent = self.link.now_ms();
        self.send_ip(mac, me, dst, PROTO_ICMP, &icmp_echo(ICMP_ECHO_REQUEST, id, seq, &data))?;
        loop {
            let now = self.link.now_ms();
            if now >= start + timeout_ms { return Err(NetError::Timeout); }
            if let Some(Incoming::Icmp { src, kind: ICMP_ECHO_REPLY, id: i, seq: s }) = self.poll() {
                if src == dst && i == id && s == seq { return Ok(self.link.now_ms() - sent); }
            }
        }
    }
}
