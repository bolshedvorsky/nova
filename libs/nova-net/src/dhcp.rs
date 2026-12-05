//! DHCP messages (RFC 2131, options RFC 2132): what the client sends and what it reads back.
use crate::wire::{Ip, Mac};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub const SERVER_PORT: u16 = 67;
pub const CLIENT_PORT: u16 = 68;
pub const DISCOVER: u8 = 1;
pub const OFFER: u8 = 2;
pub const REQUEST: u8 = 3;
pub const ACK: u8 = 5;
pub const NAK: u8 = 6;
const COOKIE: [u8; 4] = [99, 130, 83, 99];
/// Fixed BOOTP part before the magic cookie.
const FIXED: usize = 236;

/// One DHCP message, the fields Nova uses.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Message {
    pub op: u8, pub xid: u32, pub flags: u16, pub ciaddr: Ip, pub yiaddr: Ip, pub siaddr: Ip, pub chaddr: Mac,
    pub kind: u8, pub server_id: Option<Ip>, pub requested: Option<Ip>,
    pub mask: Option<Ip>, pub router: Option<Ip>, pub dns: Vec<Ip>, pub lease_secs: Option<u32>,
}

/// What the client gets: an address and how to use it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lease { pub ip: Ip, pub mask: Ip, pub router: Option<Ip>, pub dns: Vec<Ip>, pub server: Ip, pub lease_secs: u32 }

impl Lease {
    /// The lines `net dhcp` prints.
    pub fn lines(&self) -> Vec<String> {
        let mut v = Vec::new();
        v.push(format!("address  {}/{}", self.ip, self.mask.prefix_len()));
        v.push(format!("router   {}", self.router.map(|r| format!("{}", r)).unwrap_or_else(|| String::from("none"))));
        let dns: Vec<String> = self.dns.iter().map(|d| format!("{}", d)).collect();
        v.push(format!("dns      {}", if dns.is_empty() { String::from("none") } else { dns.join(" ") }));
        v.push(format!("server   {}, lease {} s", self.server, self.lease_secs));
        v
    }
}

/// A client message: DISCOVER, or REQUEST for `requested` from `server`. The broadcast flag is set so that the server
/// answers to the broadcast address (the client has no address yet).
pub fn client_message(kind: u8, xid: u32, mac: Mac, requested: Option<Ip>, server: Option<Ip>) -> Vec<u8> {
    let mut b = Vec::with_capacity(300);
    b.extend_from_slice(&[1, 1, 6, 0]);                        // BOOTREQUEST, Ethernet, 6-byte address, 0 hops
    b.extend_from_slice(&xid.to_be_bytes());
    b.extend_from_slice(&[0, 0, 0x80, 0]);                     // secs 0, flags: broadcast
    b.resize(28, 0);                                           // ciaddr, yiaddr, siaddr, giaddr
    b.extend_from_slice(&mac.0); b.resize(FIXED, 0);           // chaddr (16 bytes), sname, file
    b.extend_from_slice(&COOKIE);
    b.extend_from_slice(&[53, 1, kind]);
    if let Some(ip) = requested { b.extend_from_slice(&[50, 4]); b.extend_from_slice(&ip.0); }
    if let Some(ip) = server { b.extend_from_slice(&[54, 4]); b.extend_from_slice(&ip.0); }
    b.extend_from_slice(&[61, 7, 1]); b.extend_from_slice(&mac.0);   // client identifier: hardware type + MAC
    b.extend_from_slice(&[12, 4]); b.extend_from_slice(b"nova");      // host name
    b.extend_from_slice(&[55, 4, 1, 3, 6, 51]);               // ask for: mask, router, DNS, lease time
    b.push(255);
    b.resize(b.len().max(300), 0);                             // BOOTP minimum size (some servers want it)
    b
}

/// Parse any DHCP message (client or server); None when it is not one.
pub fn parse(b: &[u8]) -> Option<Message> {
    if b.len() < FIXED + 4 || b[1] != 1 || b[2] != 6 || b[FIXED..FIXED + 4] != COOKIE { return None; }
    let ip = |i: usize| Ip([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let mut m = Message { op: b[0], xid: u32::from_be_bytes([b[4], b[5], b[6], b[7]]), flags: u16::from_be_bytes([b[10], b[11]]),
                          ciaddr: ip(12), yiaddr: ip(16), siaddr: ip(20), ..Default::default() };
    m.chaddr.0.copy_from_slice(&b[28..34]);
    let mut i = FIXED + 4;
    while i < b.len() {
        let code = b[i];
        if code == 255 { break; }
        if code == 0 { i += 1; continue; }
        if i + 1 >= b.len() { return None; }
        let len = b[i + 1] as usize;
        let v = b.get(i + 2..i + 2 + len)?;
        let first = |v: &[u8]| if v.len() >= 4 { Some(Ip([v[0], v[1], v[2], v[3]])) } else { None };
        match code {
            53 if len == 1 => m.kind = v[0],
            54 => m.server_id = first(v),
            50 => m.requested = first(v),
            1 => m.mask = first(v),
            3 => m.router = first(v),
            6 => m.dns = v.chunks_exact(4).map(|c| Ip([c[0], c[1], c[2], c[3]])).collect(),
            51 if len == 4 => m.lease_secs = Some(u32::from_be_bytes([v[0], v[1], v[2], v[3]])),
            _ => {}
        }
        i += 2 + len;
    }
    if m.kind == 0 { return None; }
    Some(m)
}

/// The lease an ACK grants; the mask defaults to the classful one when the server sends none.
pub fn lease_from(ack: &Message) -> Lease {
    let first = ack.yiaddr.0[0];
    let classful = if first < 128 { Ip([255, 0, 0, 0]) } else if first < 192 { Ip([255, 255, 0, 0]) } else { Ip([255, 255, 255, 0]) };
    Lease { ip: ack.yiaddr, mask: ack.mask.unwrap_or(classful), router: ack.router, dns: ack.dns.clone(),
            server: ack.server_id.unwrap_or(ack.siaddr), lease_secs: ack.lease_secs.unwrap_or(0) }
}
