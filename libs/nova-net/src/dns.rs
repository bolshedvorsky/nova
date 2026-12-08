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

/// Answers kept by the network service, so that a name asked for again needs no exchange with the server. An answer is
/// kept for as long as its records say (at most an hour); failures are not kept.
pub struct Cache { entries: Vec<Entry> }
struct Entry { server: Ip, question: Vec<u8>, reply: Vec<u8>, until_ms: u64 }
const ENTRIES: usize = 32;
const LONGEST_S: u32 = 3600;

/// A query without its id, in lower case (names do not differ by case).
fn key(query: &[u8]) -> Option<Vec<u8>> {
    if query.len() < 17 || query[2] & 0x80 != 0 || query[4..6] != [0, 1] { return None; }
    Some(query[2..].to_ascii_lowercase())
}

/// How long a reply to `query` may be kept; None when it must not be kept at all.
fn lifetime(query: &[u8], b: &[u8]) -> Option<u32> {
    let be16 = |i: usize| b.get(i..i + 2).map(|s| u16::from_be_bytes([s[0], s[1]]));
    let end = skip(query, 12)? + 4;                                       // the question, as it must come back
    if b.get(..2)? != query.get(..2)? || b.get(2)? & 0x82 != 0x80 || b.get(3)? & 0x0f != 0 || be16(4)? != 1 { return None; }
    if !b.get(12..end)?.eq_ignore_ascii_case(query.get(12..end)?) { return None; }
    let (mut i, mut least) = (end, LONGEST_S);
    let answers = be16(6)?;
    for _ in 0..answers {
        i = skip(b, i)?;
        least = least.min(u32::from_be_bytes(b.get(i + 4..i + 8)?.try_into().ok()?));
        i += 10 + be16(i + 8)? as usize;
        if i > b.len() { return None; }
    }
    (answers > 0 && least > 0).then_some(least)
}

impl Default for Cache { fn default() -> Self { Self::new() } }

impl Cache {
    pub const fn new() -> Cache { Cache { entries: Vec::new() } }
    pub fn clear(&mut self) { self.entries.clear(); }

    /// The kept reply to this query, carrying this query's id.
    pub fn get(&mut self, server: Ip, query: &[u8], now_ms: u64) -> Option<Vec<u8>> {
        let k = key(query)?;
        self.entries.retain(|e| e.until_ms > now_ms);
        let mut reply = self.entries.iter().find(|e| e.server == server && e.question == k)?.reply.clone();
        reply[..2].copy_from_slice(&query[..2]);
        Some(reply)
    }

    /// Keep the server's reply, if it is one that may be kept. The oldest entry makes room.
    pub fn put(&mut self, server: Ip, query: &[u8], reply: &[u8], now_ms: u64) {
        let (Some(k), Some(secs)) = (key(query), lifetime(query, reply)) else { return };
        self.entries.retain(|e| !(e.server == server && e.question == k));
        if self.entries.len() >= ENTRIES { self.entries.remove(0); }
        self.entries.push(Entry { server, question: k, reply: reply.to_vec(), until_ms: now_ms + secs as u64 * 1000 });
    }
}
