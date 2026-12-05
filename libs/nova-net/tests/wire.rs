//! Wire formats against bytes laid out by hand from the RFCs (not by our own builders).
use nova_net::dhcp;
use nova_net::wire::*;

#[test]
fn ipv4_header_checksum_rfc_example() {
    // the classic example header (192.168.0.1 -> 192.168.0.199, UDP), checksum field zeroed: 0xb861
    let mut h = [0x45, 0x00, 0x00, 0x73, 0x00, 0x00, 0x40, 0x00, 0x40, 0x11, 0x00, 0x00, 0xc0, 0xa8, 0x00, 0x01, 0xc0, 0xa8, 0x00, 0xc7];
    assert_eq!(checksum(&h), 0xb861);
    h[10] = 0xb8; h[11] = 0x61;
    assert_eq!(checksum(&h), 0);
    // our builder makes the same header
    let p = ipv4_packet(Ip([192, 168, 0, 1]), Ip([192, 168, 0, 199]), PROTO_UDP, 0, &[0u8; 0x73 - 20]);
    assert_eq!(&p[..10], &h[..10]);
    assert_eq!(&p[12..20], &h[12..20]);
    assert_eq!(checksum(&p[..20]), 0);
}

#[test]
fn checksum_odd_length_and_carry() {
    assert_eq!(checksum(&[0xff, 0xff, 0xff, 0xff]), 0);           // 0xffff + 0xffff folds to 0xffff
    assert_eq!(checksum(&[0x01]), !0x0100u16);                     // a last odd byte is the high half
    assert_eq!(checksum(&[]), 0xffff);
}

#[test]
fn addresses() {
    assert_eq!(Ip::parse("10.0.2.15"), Some(Ip([10, 0, 2, 15])));
    for bad in ["", "10.0.2", "10.0.2.15.1", "256.0.0.1", "1..2.3", "a.b.c.d", "1.2.3.-4", "1.2.3.0004"] { assert_eq!(Ip::parse(bad), None, "{bad}"); }
    assert_eq!(format!("{}", Ip([192, 168, 64, 1])), "192.168.64.1");
    assert_eq!(format!("{}", Mac([0x52, 0x54, 0, 0x12, 0x34, 0x5f])), "52:54:00:12:34:5f");
    assert_eq!(Ip([255, 255, 255, 0]).prefix_len(), 24);
    assert_eq!(Ip([255, 255, 240, 0]).prefix_len(), 20);
    assert!(Ip([10, 0, 2, 15]).same_net(Ip([10, 0, 2, 2]), Ip([255, 255, 255, 0])));
    assert!(!Ip([10, 0, 2, 15]).same_net(Ip([10, 0, 3, 2]), Ip([255, 255, 255, 0])));
}

#[test]
fn ethernet_frames_are_padded() {
    let f = eth_frame(Mac::BROADCAST, Mac([2, 0, 0, 0, 0, 1]), ETH_ARP, &[1, 2, 3]);
    assert_eq!(f.len(), 60);
    assert_eq!(&f[..14], &[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 2, 0, 0, 0, 0, 1, 0x08, 0x06]);
    let e = parse_eth(&f).unwrap();
    assert_eq!((e.dst, e.src, e.ethertype), (Mac::BROADCAST, Mac([2, 0, 0, 0, 0, 1]), ETH_ARP));
    assert!(parse_eth(&f[..13]).is_none());
}

#[test]
fn arp_request_bytes() {
    let a = Arp { op: ARP_REQUEST, sha: Mac([0x52, 0x54, 0, 0x12, 0x34, 0x56]), spa: Ip([10, 0, 2, 15]), tha: Mac::ZERO, tpa: Ip([10, 0, 2, 2]) };
    let b = a.encode();
    assert_eq!(b, [0, 1, 8, 0, 6, 4, 0, 1, 0x52, 0x54, 0, 0x12, 0x34, 0x56, 10, 0, 2, 15, 0, 0, 0, 0, 0, 0, 10, 0, 2, 2]);
    assert_eq!(parse_arp(&b), Some(a));
    let mut ipv6 = b.clone(); ipv6[3] = 0xdd;                        // not IPv4 over Ethernet
    assert_eq!(parse_arp(&ipv6), None);
}

#[test]
fn icmp_echo_round_trip() {
    // echo request id 1 seq 1, no data: type 8, checksum = !(0x0800 + 1 + 1) = 0xf7fd
    let b = icmp_echo(ICMP_ECHO_REQUEST, 1, 1, &[]);
    assert_eq!(b, [8, 0, 0xf7, 0xfd, 0, 1, 0, 1]);
    let i = parse_icmp(&b).unwrap();
    assert_eq!((i.kind, i.id, i.seq), (ICMP_ECHO_REQUEST, 1, 1));
    let mut bad = b.clone(); bad[7] = 2;
    assert!(parse_icmp(&bad).is_none());
}

/// Independent reference: the UDP checksum by the RFC 768 definition, written out long-hand.
fn udp_reference(src: [u8; 4], dst: [u8; 4], d: &[u8]) -> u16 {
    let mut words: Vec<u32> = vec![];
    let mut pseudo = vec![]; pseudo.extend_from_slice(&src); pseudo.extend_from_slice(&dst); pseudo.extend_from_slice(&[0, 17]);
    pseudo.extend_from_slice(&(d.len() as u16).to_be_bytes());
    let mut all = pseudo; all.extend_from_slice(d); if all.len() % 2 == 1 { all.push(0); }
    for c in all.chunks(2) { words.push(((c[0] as u32) << 8) | c[1] as u32); }
    let mut s: u32 = words.iter().sum();
    while s > 0xffff { s = (s & 0xffff) + (s >> 16); }
    !(s as u16)
}

#[test]
fn udp_checksum() {
    let (src, dst) = (Ip([10, 0, 2, 15]), Ip([10, 0, 2, 3]));
    let d = udp_datagram(src, dst, 5353, 53, b"hello, nova");
    assert_eq!(&d[..6], &[0x14, 0xe9, 0, 53, 0, 19]);
    let mut zeroed = d.clone(); zeroed[6] = 0; zeroed[7] = 0;
    assert_eq!(u16::from_be_bytes([d[6], d[7]]), udp_reference(src.0, dst.0, &zeroed));
    let p = ipv4_packet(src, dst, PROTO_UDP, 7, &d);
    let ip = parse_ipv4(&p).unwrap();
    let u = parse_udp(&ip).unwrap();
    assert_eq!((u.src_port, u.dst_port, u.payload), (5353, 53, &b"hello, nova"[..]));
    let mut bad = p.clone(); let n = bad.len(); bad[n - 1] ^= 1;
    assert!(parse_udp(&parse_ipv4(&bad).unwrap()).is_none(), "a damaged datagram is dropped");
}

#[test]
fn ipv4_rejects_bad_packets() {
    let p = ipv4_packet(Ip([1, 2, 3, 4]), Ip([5, 6, 7, 8]), PROTO_ICMP, 9, &[0; 8]);
    assert!(parse_ipv4(&p).is_some());
    let mut v6 = p.clone(); v6[0] = 0x65; assert!(parse_ipv4(&v6).is_none());
    let mut sum = p.clone(); sum[8] = 1; assert!(parse_ipv4(&sum).is_none());
    assert!(parse_ipv4(&p[..27]).is_none(), "shorter than its total length");
    let mut frag = p.clone(); frag[6] = 0x20; frag[10] = 0; frag[11] = 0;   // more fragments
    let c = checksum(&frag[..20]); frag[10..12].copy_from_slice(&c.to_be_bytes());
    assert!(parse_ipv4(&frag).is_none());
    // padding after the packet (short frames are padded to 60 bytes) is cut off
    let mut padded = p.clone(); padded.extend_from_slice(&[0; 10]);
    assert_eq!(parse_ipv4(&padded).unwrap().payload.len(), 8);
}

#[test]
fn dhcp_discover_layout() {
    let mac = Mac([0x52, 0x54, 0, 0x12, 0x34, 0x56]);
    let b = dhcp::client_message(dhcp::DISCOVER, 0x01020304, mac, None, None);
    assert_eq!(b.len(), 300);
    assert_eq!(&b[..12], &[1, 1, 6, 0, 1, 2, 3, 4, 0, 0, 0x80, 0]);
    assert!(b[12..28].iter().all(|&x| x == 0));
    assert_eq!(&b[28..34], &mac.0);
    assert_eq!(&b[236..243], &[99, 130, 83, 99, 53, 1, 1]);
    let m = dhcp::parse(&b).unwrap();
    assert_eq!((m.op, m.xid, m.kind, m.chaddr, m.requested), (1, 0x01020304, dhcp::DISCOVER, mac, None));
    let r = dhcp::client_message(dhcp::REQUEST, 9, mac, Some(Ip([10, 0, 2, 15])), Some(Ip([10, 0, 2, 2])));
    assert_eq!(&r[240..253], &[53, 1, 3, 50, 4, 10, 0, 2, 15, 54, 4, 10, 0]);
    let m = dhcp::parse(&r).unwrap();
    assert_eq!((m.requested, m.server_id), (Some(Ip([10, 0, 2, 15])), Some(Ip([10, 0, 2, 2]))));
}

#[test]
fn dhcp_parse_rejects_garbage() {
    assert!(dhcp::parse(&[0u8; 100]).is_none());
    let mut b = dhcp::client_message(dhcp::DISCOVER, 1, Mac::ZERO, None, None);
    b[237] = 0; assert!(dhcp::parse(&b).is_none(), "no magic cookie");
    let mut t = dhcp::client_message(dhcp::DISCOVER, 1, Mac::ZERO, None, None);
    t.truncate(243); t[242] = 200; t.push(54); t.push(40);           // an option running past the end
    let _ = dhcp::parse(&t);                                         // must not panic
}

#[test]
fn lease_lines() {
    let l = nova_net::Lease { ip: Ip([10, 0, 2, 15]), mask: Ip([255, 255, 255, 0]), router: Some(Ip([10, 0, 2, 2])),
                              dns: vec![Ip([10, 0, 2, 3])], server: Ip([10, 0, 2, 2]), lease_secs: 86400 };
    assert_eq!(l.lines(), ["address  10.0.2.15/24", "router   10.0.2.2", "dns      10.0.2.3", "server   10.0.2.2, lease 86400 s"]);
}

#[test]
fn nic_handles() {
    use nova_net::device::{describe, is_nic};
    let nic = [(2, 1), (1, 1), (3, 11)];
    let v4 = [(2, 1), (1, 1), (3, 11), (3, 12)];
    assert!(is_nic(&nic) && !is_nic(&v4) && !is_nic(&[(2, 1), (1, 1), (3, 11), (3, 13)]));
    assert!(is_nic(&[]), "a handle without a device path is taken as it is");
    assert_eq!(describe(&nic), "acpi/pci/mac");
    assert_eq!(describe(&v4), "acpi/pci/mac/ipv4");
    assert_eq!(describe(&[(4, 9)]), "4.9");
    assert_eq!(describe(&[]), "no device path");
}
