//! TCP against a small server on a simulated link, and the DNS, SNTP and HTTP formats.
use nova_net::dhcp::Lease;
use nova_net::stack::Probe;
use nova_net::tcp::{self, Segment, ABANDONED_MS, ACK, FIN, PSH, RST, SYN};
use nova_net::wire::*;
use nova_net::{dns, http, sntp, Link, NetError, Stack};
use std::collections::VecDeque;

const ME: Mac = Mac([2, 0, 0, 0, 0, 1]);
const PEER_MAC: Mac = Mac([2, 0, 0, 0, 0, 2]);
const MY_IP: Ip = Ip([10, 0, 0, 2]);
const PEER: Ip = Ip([10, 0, 0, 1]);

/// A server on port 80: accepts, collects what we send, answers the first data with `reply` and closes.
#[derive(Default)]
struct Server { now: u64, inbox: VecDeque<Vec<u8>>, got: Vec<u8>, reply: Vec<u8>, seq: u32, drop: usize, flags: Vec<u8>, refuse: bool, expect: u32, win: u16, drop_data_seg: Option<usize>, data_segs: usize, back_to_back: usize }

impl Server {
    fn ip(&mut self, src: Ip, proto: u8, payload: &[u8]) { self.inbox.push_back(eth_frame(ME, PEER_MAC, ETH_IPV4, &ipv4_packet(src, MY_IP, proto, 1, payload))); }
    fn seg(&mut self, to: u16, seq: u32, ack: u32, flags: u8, data: &[u8]) {
        let b = tcp::build(PEER, MY_IP, &Segment { src_port: 80, dst_port: to, seq, ack, flags, window: if self.win == 0 { 4096 } else { self.win }, data });
        self.ip(PEER, tcp::PROTO_TCP, &b);
    }
}

impl Link for Server {
    fn mac(&self) -> Mac { ME }
    fn now_ms(&mut self) -> u64 { self.now }
    fn recv(&mut self, buf: &mut [u8]) -> Option<usize> {
        self.now += 1;
        let f = self.inbox.pop_front()?;
        buf[..f.len()].copy_from_slice(&f);
        Some(f.len())
    }
    fn send(&mut self, f: &[u8]) -> bool {
        if self.drop > 0 { self.drop -= 1; return true; }
        let e = parse_eth(f).unwrap();
        if e.ethertype == ETH_ARP {
            let a = parse_arp(e.payload).unwrap();
            let r = Arp { op: ARP_REPLY, sha: PEER_MAC, spa: a.tpa, tha: ME, tpa: MY_IP };
            self.inbox.push_back(eth_frame(ME, PEER_MAC, ETH_ARP, &r.encode()));
            return true;
        }
        let ip = parse_ipv4(e.payload).unwrap();
        if ip.proto == PROTO_ICMP {                                   // a router that drops the first hop
            let kind = if ip.ttl == 1 { ICMP_TIME_EXCEEDED } else { ICMP_ECHO_REPLY };
            let i = parse_icmp(ip.payload).unwrap();
            let reply = if ip.ttl == 1 {
                let quoted = &e.payload[..28];
                let mut m = vec![kind, 0, 0, 0, 0, 0, 0, 0]; m.extend_from_slice(quoted);
                let c = checksum(&m); m[2..4].copy_from_slice(&c.to_be_bytes()); m
            } else { icmp_echo(kind, i.id, i.seq, i.data) };
            let from = if ip.ttl == 1 { PEER } else { ip.dst };
            self.ip(from, PROTO_ICMP, &reply);
            return true;
        }
        let s = tcp::parse(ip.src, ip.dst, ip.payload).expect("a valid segment");
        self.flags.push(s.flags);
        if self.refuse { self.seg(s.src_port, 0, s.seq + 1, RST | ACK, &[]); return true; }
        if s.flags & SYN != 0 { self.expect = s.seq + 1; self.seq = 1000; self.seg(s.src_port, 999, s.seq + 1, SYN | ACK, &[]); return true; }
        if !s.data.is_empty() {
            self.data_segs += 1;
            self.back_to_back = self.back_to_back.max(self.inbox.len());       // acknowledgements the sender has not read yet: segments sent without waiting
            if self.drop_data_seg == Some(self.data_segs) { return true; }       // this segment is lost on the way
            if s.seq != self.expect { let e = self.expect; self.seg(s.src_port, self.seq, e, ACK, &[]); return true; }   // out of order: ask again
            self.got.extend_from_slice(s.data);
            self.expect = s.seq + s.data.len() as u32;
            let ack = self.expect;
            self.seg(s.src_port, self.seq, ack, ACK, &[]);
            let reply = std::mem::take(&mut self.reply);
            if !reply.is_empty() {
                for part in reply.chunks(1000) { self.seg(s.src_port, self.seq, ack, ACK | PSH, part); self.seq += part.len() as u32; }
                self.seg(s.src_port, self.seq, ack, ACK | FIN, &[]); self.seq += 1;
            }
        } else if s.flags & FIN != 0 { self.seg(s.src_port, self.seq, s.seq + 1, ACK, &[]); }
        true
    }
}

fn stack(server: Server) -> Stack<Server> {
    let mut s = Stack::new(server);
    s.lease = Some(Lease { ip: MY_IP, mask: Ip([255, 255, 255, 0]), router: Some(PEER), dns: vec![], server: PEER, lease_secs: 0 });
    s
}

#[test]
fn tcp_request_and_reply() {
    let reply: Vec<u8> = (0..5000u32).map(|i| i as u8).collect();
    let mut s = stack(Server { reply: reply.clone(), ..Default::default() });
    let c = s.tcp_connect(PEER, 80, 7000, 3000).unwrap();
    assert_eq!(s.tcp_send(c, b"hello", 3000), Ok(5));
    let mut got = Vec::new();
    let mut buf = [0u8; 700];
    loop { match s.tcp_recv(c, &mut buf, 1000).unwrap() { 0 => break, n => got.extend_from_slice(&buf[..n]) } }
    assert_eq!(got, reply);
    assert_eq!(s.link.got, b"hello");
    s.tcp_close(c);
    assert!(s.conns[c].is_none());
    assert!(s.link.flags.iter().any(|f| f & FIN != 0));
}

#[test]
fn tcp_retransmits_and_reports_refusal_and_silence() {
    let mut s = stack(Server::default());
    let c = s.tcp_connect(PEER, 80, 1, 3000).unwrap();
    s.link.drop = 1;
    assert_eq!(s.tcp_send(c, b"again", 5000), Ok(5));
    assert!(s.link.now >= 1000, "sent again after a second");
    assert_eq!(s.link.got, b"again");
    assert_eq!(s.tcp_recv(c, &mut [0; 16], 500), Err(NetError::Timeout));
    let mut s = stack(Server { refuse: true, ..Default::default() });
    assert_eq!(s.tcp_connect(PEER, 80, 1, 3000), Err(NetError::Reset));
    assert!(s.conns.iter().all(|c| c.is_none()));
}

#[test]
fn probes_see_the_hops() {
    let mut s = stack(Server::default());
    let far = Ip([9, 9, 9, 9]);
    assert_eq!(s.probe(far, 1, 5, 1, 1000).map(|r| (r.0, r.1)), Ok((PEER, Probe::TimeExceeded)));
    assert_eq!(s.probe(far, 2, 5, 2, 1000).map(|r| (r.0, r.1)), Ok((far, Probe::Reply)));
}

#[test]
fn dns_query_and_answer() {
    let q = dns::query(0x1234, "example.com").unwrap();
    assert_eq!(&q[12..], b"\x07example\x03com\x00\x00\x01\x00\x01");
    assert!(dns::query(1, "a..b").is_none());
    let mut a = q.clone();
    a[2] = 0x81; a[3] = 0x80; a[7] = 2;
    a.extend_from_slice(&[0xc0, 12, 0, 5, 0, 1, 0, 0, 0, 60, 0, 2, 0xc0, 12]);        // a CNAME, skipped
    a.extend_from_slice(&[0xc0, 12, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 93, 184, 216, 34]);
    assert_eq!(dns::answer(0x1234, &a), Ok(vec![Ip([93, 184, 216, 34])]));
    assert_eq!(dns::answer(1, &a), Err(dns::Error::Malformed));
    a[3] = 0x83;
    assert_eq!(dns::answer(0x1234, &a), Err(dns::Error::NoSuchName));
    assert_eq!(dns::answer(0x1234, &a[..11]), Err(dns::Error::Malformed));
}

#[test]
fn sntp_time() {
    let mut r = sntp::request();
    assert_eq!(sntp::unix_time(&r), None, "our own request is no reply");
    r[0] = 0x24; r[1] = 2;
    r[40..44].copy_from_slice(&(2_208_988_800u32 + 1_000_000_000).to_be_bytes());
    assert_eq!(sntp::unix_time(&r), Some(1_000_000_000));
    assert_eq!(sntp::civil(1_000_000_000), (2001, 9, 9, 1, 46, 40));
}

#[test]
fn http_urls_and_heads() {
    let u = http::url("http://example.com:8080/a/b.txt?x=1").unwrap();
    assert_eq!((u.host.as_str(), u.port, u.path.as_str(), u.file_name()), ("example.com", 8080, "/a/b.txt?x=1", "b.txt"));
    assert!(!u.https);
    assert!(u.request().starts_with("GET /a/b.txt?x=1 HTTP/1.0\r\nHost: example.com:8080\r\n"));
    assert_eq!(http::url("example.com").unwrap().file_name(), "index.html");
    let s = http::url("https://example.com/x").unwrap();
    assert_eq!((s.https, s.port, s.path.as_str()), (true, 443, "/x"));
    assert!(http::url("https://example.com:8443").unwrap().request().contains("Host: example.com:8443\r\n"));
    assert!(http::url("https://example.com").unwrap().request().contains("Host: example.com\r\n"));
    assert_eq!(http::url("ftp://example.com"), None);
    assert_eq!(http::url("http://a:b/"), None);
    let r = b"HTTP/1.1 301 Moved\r\nContent-Length: 3\r\nLocation: http://x/\r\n\r\nabc";
    let h = http::head(r).unwrap();
    assert_eq!((h.status, h.length, h.location.as_deref(), &r[h.body_at..]), (301, Some(3), Some("http://x/"), &b"abc"[..]));
    assert_eq!(http::head(b"HTTP/1.0 200 OK\r\n"), None);
}

#[test]
fn an_abandoned_connection_is_reset_and_freed() {
    let mut s = stack(Server::default());
    let c = s.tcp_connect(PEER, 80, 7000, 3000).unwrap();
    s.link.now += ABANDONED_MS - 1000;
    s.tcp_reap();
    assert!(s.conns[c].is_some(), "still within its time");
    assert_eq!(s.tcp_recv(c, &mut [0; 16], 0), Err(NetError::Timeout));    // a call: the time starts again
    s.link.now += ABANDONED_MS - 1000;
    s.tcp_reap();
    assert!(s.conns[c].is_some());
    s.link.now += 1000;
    s.tcp_reap();
    assert!(s.conns[c].is_none());
    assert!(s.link.flags.last().is_some_and(|f| f & RST != 0));
}

#[test]
fn several_segments_are_in_flight_and_a_lost_one_is_sent_again() {
    let data: Vec<u8> = (0..20_000u32).map(|i| (i * 7) as u8).collect();
    // a roomy window: the whole burst goes out and is acknowledged in a fraction of the stop-and-wait time
    let mut s = stack(Server { win: 60_000, ..Default::default() });
    let c = s.tcp_connect(PEER, 80, 7000, 3000).unwrap();
    assert_eq!(s.tcp_send(c, &data, 5000), Ok(20_000));
    assert_eq!(s.link.got, data);
    assert!(s.link.back_to_back >= 5, "segments went out back to back: {}", s.link.back_to_back);
    // the same with a window of one segment (stop and wait) takes longer
    let mut s2 = stack(Server { win: 1460, ..Default::default() });
    let c2 = s2.tcp_connect(PEER, 80, 7000, 3000).unwrap();
    let mut left = &data[..];
    while !left.is_empty() { let n = s2.tcp_send(c2, left, 5000).unwrap(); left = &left[n..]; }
    assert_eq!(s2.link.got, data);
    assert!(s2.link.back_to_back <= 1, "one at a time: {}", s2.link.back_to_back);
    // the third data segment is lost: the receiver asks again and the sender goes back
    let mut s3 = stack(Server { win: 60_000, drop_data_seg: Some(3), ..Default::default() });
    let c3 = s3.tcp_connect(PEER, 80, 7000, 3000).unwrap();
    let mut left = &data[..];
    let mut calls = 0;
    while !left.is_empty() { let n = s3.tcp_send(c3, left, 5000).unwrap(); left = &left[n..]; calls += 1; assert!(calls < 20); }
    assert_eq!(s3.link.got, data, "arrives complete and in order");
    assert!(s3.link.now >= 1000, "the lost segment was sent again after a second");
}

/// A client on the network that connects to us: answers our SYN-ACK, sends a request, acknowledges what we send.
#[derive(Default)]
struct Client { now: u64, inbox: VecDeque<Vec<u8>>, got: Vec<u8>, flags: Vec<u8>, my_seq: u32, their_next: u32, lost_synack: bool }

const CLIENT_PORT: u16 = 40000;

impl Client {
    fn seg(&mut self, to: u16, seq: u32, ack: u32, flags: u8, data: &[u8]) {
        let b = tcp::build(PEER, MY_IP, &Segment { src_port: CLIENT_PORT, dst_port: to, seq, ack, flags, window: 8192, data });
        self.inbox.push_back(eth_frame(ME, PEER_MAC, ETH_IPV4, &ipv4_packet(PEER, MY_IP, tcp::PROTO_TCP, 1, &b)));
    }
    fn syn(&mut self, to: u16) { self.my_seq = 5000; self.seg(to, 5000, 0, SYN, &[]); }
}

impl Link for Client {
    fn mac(&self) -> Mac { ME }
    fn now_ms(&mut self) -> u64 { self.now }
    fn recv(&mut self, buf: &mut [u8]) -> Option<usize> {
        self.now += 1;
        let f = self.inbox.pop_front()?;
        buf[..f.len()].copy_from_slice(&f);
        Some(f.len())
    }
    fn send(&mut self, f: &[u8]) -> bool {
        let e = parse_eth(f).unwrap();
        if e.ethertype == ETH_ARP { panic!("answering a neighbour must not need ARP"); }
        let ip = parse_ipv4(e.payload).unwrap();
        let s = tcp::parse(ip.src, ip.dst, ip.payload).expect("a valid segment");
        assert_eq!(e.dst, PEER_MAC, "the answer goes to the hardware address the frame came from");
        self.flags.push(s.flags);
        if s.flags & (SYN | ACK) == SYN | ACK {
            if self.lost_synack { self.lost_synack = false; return true; }
            self.their_next = s.seq + 1;
            self.my_seq = 5001;
            self.seg(s.src_port, 5001, self.their_next, ACK, b"GET / HTTP/1.0\r\n\r\n");
        } else if s.flags & RST != 0 {
        } else if !s.data.is_empty() {
            self.got.extend_from_slice(s.data);
            self.their_next = s.seq + s.data.len() as u32;
            let (seq, ack) = (self.my_seq + 18, self.their_next);
            self.seg(s.src_port, seq, ack, ACK, &[]);
        } else if s.flags & FIN != 0 { }
        true
    }
}

#[test]
fn a_listener_accepts_a_connection_and_serves_it() {
    let mut s = Stack::new(Client::default());
    s.lease = Some(Lease { ip: MY_IP, mask: Ip([255, 255, 255, 0]), router: Some(PEER), dns: vec![], server: PEER, lease_secs: 0 });
    let l = s.tcp_listen(8080).unwrap();
    assert_eq!(s.tcp_listen(8080), Err(NetError::InUse));
    assert_eq!(s.tcp_accept(l, 50), Err(NetError::Timeout), "nobody has come");
    s.link.syn(8080);
    let c = s.tcp_accept(l, 500).unwrap();
    let mut buf = [0u8; 64];
    let n = s.tcp_recv(c, &mut buf, 500).unwrap();
    assert_eq!(&buf[..n], b"GET / HTTP/1.0\r\n\r\n");
    assert_eq!(s.tcp_send(c, b"HTTP/1.0 200 OK\r\n\r\nhello", 1000), Ok(24));
    assert_eq!(s.link.got, b"HTTP/1.0 200 OK\r\n\r\nhello");
    s.tcp_close(c);
    assert!(s.link.flags.iter().any(|f| f & FIN != 0));
    assert!(s.conns[c].is_none());
    // a SYN for a port nobody listens on is refused
    s.link.seg(9999, 7000, 0, SYN, &[]);
    for _ in 0..3 { s.poll(); }
    assert!(s.link.flags.last().is_some_and(|f| f & RST != 0));
    // stop listening: the port is free again, and a late SYN is refused
    s.tcp_unlisten(l);
    assert!(s.tcp_listen(8080).is_ok());
}

#[test]
fn a_lost_syn_ack_is_sent_again_when_the_client_repeats_its_syn() {
    let mut s = Stack::new(Client { lost_synack: true, ..Default::default() });
    s.lease = Some(Lease { ip: MY_IP, mask: Ip([255, 255, 255, 0]), router: Some(PEER), dns: vec![], server: PEER, lease_secs: 0 });
    let l = s.tcp_listen(8080).unwrap();
    s.link.syn(8080);
    assert_eq!(s.tcp_accept(l, 20), Err(NetError::Timeout), "the handshake is not complete");
    assert_eq!(s.conns.iter().flatten().count(), 1, "half open");
    s.link.syn(8080);                                              // the client's retransmission
    assert!(s.tcp_accept(l, 500).is_ok());
}

#[test]
fn an_unused_listener_goes_away() {
    let mut s = Stack::new(Client::default());
    s.lease = Some(Lease { ip: MY_IP, mask: Ip([255, 255, 255, 0]), router: Some(PEER), dns: vec![], server: PEER, lease_secs: 0 });
    let l = s.tcp_listen(80).unwrap();
    s.link.now += tcp::LISTENER_IDLE_MS - 1;
    s.tcp_reap();
    assert!(s.listeners[l].is_some());
    s.link.now += 1;
    s.tcp_reap();
    assert!(s.listeners[l].is_none());
}

#[test]
fn http_server_helpers() {
    assert_eq!(http::request_line(b"GET /a/b.txt HTTP/1.1\r\nHost: x\r\n\r\n"), Some(("GET".into(), "/a/b.txt".into())));
    assert_eq!(http::request_line(b"GET / HTTP/1.0\r\nHost: x\r\n"), None, "the head is not complete yet");
    assert_eq!(http::request_line(b"GET /\r\n\r\n"), None);
    assert_eq!(http::request_line(b"junk\r\n\r\n"), None);
    assert_eq!(http::safe_path("/a/b.txt?x=1"), Some(vec!["a".to_string(), "b.txt".to_string()]));
    assert_eq!(http::safe_path("/"), Some(vec![]));
    assert_eq!(http::safe_path("//a/./b/"), Some(vec!["a".to_string(), "b".to_string()]));
    assert_eq!(http::safe_path("/a%20b"), Some(vec!["a b".to_string()]));
    assert_eq!(http::safe_path("/../etc"), None);
    assert_eq!(http::safe_path("/a/%2e%2e/b"), None, "an encoded .. is still ..");
    assert_eq!(http::safe_path("/a\\b"), None);
    assert_eq!(http::safe_path("/%00"), None);
    assert_eq!(http::safe_path("/%zz"), None);
    assert_eq!((http::mime("x.HTML"), http::mime("a.png"), http::mime("noext"), http::mime("a.rs")), ("text/html", "image/png", "application/octet-stream", "text/plain"));
    assert!(http::response_head(404, "text/plain", 9).starts_with("HTTP/1.0 404 Not Found\r\n"));
    assert!(http::response_head(200, "text/html", 5).ends_with("Content-Length: 5\r\nConnection: close\r\n\r\n"));
    assert_eq!(http::escape("<a href=\"x\">&</a>"), "&lt;a href=&quot;x&quot;&gt;&amp;&lt;/a&gt;");
}

#[test]
fn dns_answers_are_kept_for_as_long_as_they_say() {
    // the reply to `q`: its question, then one A record with the given TTL
    let answered = |q: &[u8], ttl: u32| {
        let mut a = q.to_vec();
        a[2] = 0x81; a[3] = 0x80; a[7] = 1;
        a.extend_from_slice(&[0xc0, 12, 0, 1, 0, 1]);
        a.extend_from_slice(&ttl.to_be_bytes());
        a.extend_from_slice(&[0, 4, 1, 2, 3, 4]);
        a
    };
    let server = Ip([10, 0, 2, 3]);
    let q = dns::query(1, "Example.com").unwrap();
    let mut c = dns::Cache::new();
    c.put(server, &q, &answered(&q, 60), 1_000);
    let again = dns::query(2, "example.COM").unwrap();                      // other id, other case
    let r = c.get(server, &again, 2_000).unwrap();
    assert_eq!(dns::answer(2, &r), Ok(vec![Ip([1, 2, 3, 4])]));
    assert!(c.get(Ip([1, 1, 1, 1]), &again, 2_000).is_none());             // another server may say otherwise
    assert!(c.get(server, &dns::query(3, "other.com").unwrap(), 2_000).is_none());
    assert!(c.get(server, &again, 61_000).is_none());                       // 60 s are over
    // at most an hour, however long the record says
    c.put(server, &q, &answered(&q, 1_000_000), 0);
    assert!(c.get(server, &q, 3_599_000).is_some() && c.get(server, &q, 3_600_000).is_none());
    // not kept: "do not cache", an error, a truncated reply, another id, an answer to another question, no records
    let mut error = answered(&q, 60); error[3] = 0x83;
    let mut cut = answered(&q, 60); cut[2] |= 2;
    let mut stranger = answered(&q, 60); stranger[1] ^= 1;
    let other = answered(&dns::query(1, "attacker.net").unwrap(), 60);
    let mut empty = q.clone(); empty[2] = 0x81;
    for bad in [answered(&q, 0), error, cut, stranger, other, empty, answered(&q, 60)[..30].to_vec()] {
        c.put(server, &q, &bad, 0);
        assert!(c.get(server, &q, 0).is_none(), "{:?}", bad);
    }
    // bounded: the oldest makes room
    for i in 0..40 {
        let q = dns::query(1, &format!("host{}.test", i)).unwrap();
        c.put(server, &q, &answered(&q, 60), 0);
    }
    assert!(c.get(server, &dns::query(1, "host0.test").unwrap(), 0).is_none());
    assert!(c.get(server, &dns::query(1, "host39.test").unwrap(), 0).is_some());
}
