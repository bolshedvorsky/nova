//! DNS (RFC 1035): ask for the IPv4 addresses of a name, read the answer.
use crate::wire::Ip;
use alloc::vec::Vec;

pub const PORT: u16 = 53;

/// A recursive query for the A records of `name`; None when the name cannot be encoded.
pub fn query(id: u16, name: &str) -> Option<Vec<u8>> {
    let name = name.strip_suffix('.').unwrap_or(name);
    if name.is_empty() || name.len() > 253 { return None; }
    let mut b = Vec::new();
    b.extend_from_slice(&id.to_be_bytes());
    b.extend_from_slice(&[1, 0, 0, 1, 0, 0, 0, 0, 0, 0]);       // recursion desired, one question
    for label in name.split('.') {
        if label.is_empty() || label.len() > 63 { return None; }
        b.push(label.len() as u8); b.extend_from_slice(label.as_bytes());
    }
    b.extend_from_slice(&[0, 0, 1, 0, 1]);                      // end of name, type A, class IN
    Some(b)
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error { Malformed, NoSuchName, Server(u8) }

/// Step over a (possibly compressed) name.
fn skip(b: &[u8], mut i: usize) -> Option<usize> {
    loop {
        let n = *b.get(i)? as usize;
        if n == 0 { return Some(i + 1); }
        if n & 0xc0 == 0xc0 { return Some(i + 2); }
        i += n + 1;
    }
}

/// The addresses in the answer to query `id` (empty when the name has none).
pub fn answer(id: u16, b: &[u8]) -> Result<Vec<Ip>, Error> {
    let be16 = |i: usize| b.get(i..i + 2).map(|s| u16::from_be_bytes([s[0], s[1]])).ok_or(Error::Malformed);
    if b.len() < 12 || be16(0)? != id || b[2] & 0x80 == 0 { return Err(Error::Malformed); }
    match b[3] & 0x0f { 0 => {} 3 => return Err(Error::NoSuchName), c => return Err(Error::Server(c)) }
    let mut i = 12;
    for _ in 0..be16(4)? { i = skip(b, i).ok_or(Error::Malformed)? + 4; }
    let mut out = Vec::new();
    for _ in 0..be16(6)? {
        i = skip(b, i).ok_or(Error::Malformed)?;
        let (kind, class, len) = (be16(i)?, be16(i + 2)?, be16(i + 8)? as usize);
        let data = b.get(i + 10..i + 10 + len).ok_or(Error::Malformed)?;
        if kind == 1 && class == 1 && len == 4 { out.push(Ip([data[0], data[1], data[2], data[3]])); }
        i += 10 + len;
    }
    Ok(out)
}
