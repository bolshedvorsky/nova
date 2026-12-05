//! Wire formats: addresses, the Internet checksum, Ethernet II, ARP, IPv4, ICMP and UDP. Parsers check lengths and
//! checksums and return None for anything malformed; builders return whole packets.
use alloc::vec::Vec;
use core::fmt;

pub const ETH_IPV4: u16 = 0x0800;
pub const ETH_ARP: u16 = 0x0806;
pub const PROTO_ICMP: u8 = 1;
pub const PROTO_UDP: u8 = 17;
/// Smallest Ethernet frame without the CRC (the NIC adds it); shorter frames are padded with zeros.
pub const ETH_MIN: usize = 60;
pub const ETH_HEADER: usize = 14;

fn be16(b: &[u8], i: usize) -> u16 { u16::from_be_bytes([b[i], b[i + 1]]) }

// ---------------------------------------------------------------- addresses
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Mac(pub [u8; 6]);
impl Mac {
    pub const BROADCAST: Mac = Mac([0xff; 6]);
    pub const ZERO: Mac = Mac([0; 6]);
    fn at(b: &[u8], i: usize) -> Mac { let mut m = [0u8; 6]; m.copy_from_slice(&b[i..i + 6]); Mac(m) }
}
impl fmt::Display for Mac {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let m = self.0;
        write!(f, "{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}", m[0], m[1], m[2], m[3], m[4], m[5])
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Ip(pub [u8; 4]);
impl Ip {
    pub const ZERO: Ip = Ip([0; 4]);
    pub const BROADCAST: Ip = Ip([255; 4]);
    fn at(b: &[u8], i: usize) -> Ip { Ip([b[i], b[i + 1], b[i + 2], b[i + 3]]) }
    pub fn to_u32(self) -> u32 { u32::from_be_bytes(self.0) }
    /// Same subnet under `mask`.
    pub fn same_net(self, other: Ip, mask: Ip) -> bool { self.to_u32() & mask.to_u32() == other.to_u32() & mask.to_u32() }
    /// Dotted quad "10.0.2.15"; None for anything else.
    pub fn parse(s: &str) -> Option<Ip> {
        let mut out = [0u8; 4];
        let mut parts = s.split('.');
        for o in out.iter_mut() {
            let p = parts.next()?;
            if p.is_empty() || p.len() > 3 || !p.bytes().all(|c| c.is_ascii_digit()) { return None; }
            let v: u32 = p.parse().ok()?;
            if v > 255 { return None; }
            *o = v as u8;
        }
        if parts.next().is_some() { return None; }
        Some(Ip(out))
    }
    /// Prefix length of a netmask (255.255.255.0 = 24).
    pub fn prefix_len(self) -> u32 { self.to_u32().leading_ones() }
}
impl fmt::Display for Ip {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { write!(f, "{}.{}.{}.{}", self.0[0], self.0[1], self.0[2], self.0[3]) }
}

// ---------------------------------------------------------------- checksum (RFC 1071)
/// Add `data` as big-endian 16-bit words to a running sum (an odd last byte is padded with a zero).
pub fn sum16(mut acc: u32, data: &[u8]) -> u32 {
    let mut i = 0;
    while i + 1 < data.len() { acc += be16(data, i) as u32; i += 2; }
    if i < data.len() { acc += (data[i] as u32) << 8; }
    acc
}
/// Fold a running sum and take the ones' complement.
pub fn finish(mut acc: u32) -> u16 {
    while acc >> 16 != 0 { acc = (acc & 0xffff) + (acc >> 16); }
    !(acc as u16)
}
/// The Internet checksum of `data`; a block that carries its own correct checksum gives 0.
pub fn checksum(data: &[u8]) -> u16 { finish(sum16(0, data)) }

// ---------------------------------------------------------------- Ethernet II
pub struct Eth<'a> { pub dst: Mac, pub src: Mac, pub ethertype: u16, pub payload: &'a [u8] }
pub fn parse_eth(f: &[u8]) -> Option<Eth<'_>> {
    if f.len() < ETH_HEADER { return None; }
    Some(Eth { dst: Mac::at(f, 0), src: Mac::at(f, 6), ethertype: be16(f, 12), payload: &f[ETH_HEADER..] })
}
pub fn eth_frame(dst: Mac, src: Mac, ethertype: u16, payload: &[u8]) -> Vec<u8> {
    let mut f = Vec::with_capacity((ETH_HEADER + payload.len()).max(ETH_MIN));
    f.extend_from_slice(&dst.0); f.extend_from_slice(&src.0); f.extend_from_slice(&ethertype.to_be_bytes()); f.extend_from_slice(payload);
    if f.len() < ETH_MIN { f.resize(ETH_MIN, 0); }
    f
}

// ---------------------------------------------------------------- ARP (RFC 826), Ethernet + IPv4 only
pub const ARP_REQUEST: u16 = 1;
pub const ARP_REPLY: u16 = 2;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Arp { pub op: u16, pub sha: Mac, pub spa: Ip, pub tha: Mac, pub tpa: Ip }
pub fn parse_arp(b: &[u8]) -> Option<Arp> {
    if b.len() < 28 || be16(b, 0) != 1 || be16(b, 2) != ETH_IPV4 || b[4] != 6 || b[5] != 4 { return None; }
    Some(Arp { op: be16(b, 6), sha: Mac::at(b, 8), spa: Ip::at(b, 14), tha: Mac::at(b, 18), tpa: Ip::at(b, 24) })
}
impl Arp {
    pub fn encode(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(28);
        b.extend_from_slice(&[0, 1, 0x08, 0x00, 6, 4]); b.extend_from_slice(&self.op.to_be_bytes());
        b.extend_from_slice(&self.sha.0); b.extend_from_slice(&self.spa.0); b.extend_from_slice(&self.tha.0); b.extend_from_slice(&self.tpa.0);
        b
    }
}

// ---------------------------------------------------------------- IPv4 (RFC 791), no options sent, no fragments
pub struct Ipv4<'a> { pub src: Ip, pub dst: Ip, pub proto: u8, pub ttl: u8, pub id: u16, pub payload: &'a [u8] }
pub fn parse_ipv4(b: &[u8]) -> Option<Ipv4<'_>> {
    if b.len() < 20 || b[0] >> 4 != 4 { return None; }
    let ihl = (b[0] & 0x0f) as usize * 4;
    let total = be16(b, 2) as usize;
    if ihl < 20 || total < ihl || total > b.len() || checksum(&b[..ihl]) != 0 { return None; }
    if be16(b, 6) & 0x3fff != 0 { return None; }   // a fragment (more-fragments set or an offset): not reassembled
    Some(Ipv4 { src: Ip::at(b, 12), dst: Ip::at(b, 16), proto: b[9], ttl: b[8], id: be16(b, 4), payload: &b[ihl..total] })
}
pub fn ipv4_packet(src: Ip, dst: Ip, proto: u8, id: u16, payload: &[u8]) -> Vec<u8> { ipv4_packet_ttl(src, dst, proto, id, 64, payload) }
pub fn ipv4_packet_ttl(src: Ip, dst: Ip, proto: u8, id: u16, ttl: u8, payload: &[u8]) -> Vec<u8> {
    let total = (20 + payload.len()) as u16;
    let mut b = Vec::with_capacity(total as usize);
    b.extend_from_slice(&[0x45, 0]); b.extend_from_slice(&total.to_be_bytes()); b.extend_from_slice(&id.to_be_bytes());
    b.extend_from_slice(&[0x40, 0, ttl, proto, 0, 0]);   // don't fragment
    b.extend_from_slice(&src.0); b.extend_from_slice(&dst.0);
    let c = checksum(&b); b[10..12].copy_from_slice(&c.to_be_bytes());
    b.extend_from_slice(payload);
    b
}

// ---------------------------------------------------------------- ICMP (RFC 792): echo only
pub const ICMP_ECHO_REPLY: u8 = 0;
pub const ICMP_ECHO_REQUEST: u8 = 8;
pub const ICMP_UNREACHABLE: u8 = 3;
pub const ICMP_TIME_EXCEEDED: u8 = 11;
pub struct Icmp<'a> { pub kind: u8, pub code: u8, pub id: u16, pub seq: u16, pub data: &'a [u8] }
pub fn parse_icmp(b: &[u8]) -> Option<Icmp<'_>> {
    if b.len() < 8 || checksum(b) != 0 { return None; }
    Some(Icmp { kind: b[0], code: b[1], id: be16(b, 4), seq: be16(b, 6), data: &b[8..] })
}
pub fn icmp_echo(kind: u8, id: u16, seq: u16, data: &[u8]) -> Vec<u8> {
    let mut b = Vec::with_capacity(8 + data.len());
    b.extend_from_slice(&[kind, 0, 0, 0]); b.extend_from_slice(&id.to_be_bytes()); b.extend_from_slice(&seq.to_be_bytes()); b.extend_from_slice(data);
    let c = checksum(&b); b[2..4].copy_from_slice(&c.to_be_bytes());
    b
}

// ---------------------------------------------------------------- UDP (RFC 768)
pub struct Udp<'a> { pub src_port: u16, pub dst_port: u16, pub payload: &'a [u8] }
fn pseudo(src: Ip, dst: Ip, len: usize) -> u32 {
    let acc = sum16(sum16(0, &src.0), &dst.0);
    acc + PROTO_UDP as u32 + len as u32
}
/// The UDP datagram in an IPv4 packet; a nonzero checksum must verify (zero means "not computed").
pub fn parse_udp<'a>(ip: &Ipv4<'a>) -> Option<Udp<'a>> {
    let b = ip.payload;
    if b.len() < 8 { return None; }
    let len = be16(b, 4) as usize;
    if len < 8 || len > b.len() { return None; }
    if be16(b, 6) != 0 && finish(sum16(pseudo(ip.src, ip.dst, len), &b[..len])) != 0 { return None; }
    Some(Udp { src_port: be16(b, 0), dst_port: be16(b, 2), payload: &b[8..len] })
}
pub fn udp_datagram(src: Ip, dst: Ip, src_port: u16, dst_port: u16, payload: &[u8]) -> Vec<u8> {
    let len = 8 + payload.len();
    let mut b = Vec::with_capacity(len);
    b.extend_from_slice(&src_port.to_be_bytes()); b.extend_from_slice(&dst_port.to_be_bytes());
    b.extend_from_slice(&(len as u16).to_be_bytes()); b.extend_from_slice(&[0, 0]); b.extend_from_slice(payload);
    let mut c = finish(sum16(pseudo(src, dst, len), &b));
    if c == 0 { c = 0xffff; }
    b[6..8].copy_from_slice(&c.to_be_bytes());
    b
}
