//! The host clipboard bridge: the protocol spoken over the VM's serial port (pure, no firmware; the platform moves the bytes
//! through `Env::host_read` / `Env::host_write`). The host side is `scripts/vmclip.py`.
//!
//! Everything is ASCII lines starting with `NCB1`; other lines (firmware console noise) are ignored. The serial port loses
//! data when a large burst arrives, so host to guest transfers are chunked, checksummed and acknowledged one chunk at a time:
//!
//! ```text
//! host  -> guest   NCB1 S <i>/<n> <base64 chunk | -> <crc16 hex>    a chunk of new clipboard text (i from 0)
//! guest -> host    NCB1 A <i>                                         chunk i stored (also for a repeated chunk)
//! guest -> host    NCB1 N <i>                                         chunk i wanted (bad checksum or a gap)
//! host  -> guest   NCB1 G                                             send me your clipboard
//! guest -> host    NCB1 D <i>/<n> <base64 chunk | -> <crc16 hex>     the clipboard, all chunks
//! guest -> host    NCB1 C <len>                                       a client changed the clipboard (host: ask with G)
//! host  -> guest   NCB1 P        guest -> host   NCB1 R               ping / pong
//! ```
use alloc::string::String;
use alloc::vec::Vec;

/// Payload bytes per chunk (about 260 characters per line).
pub const CHUNK: usize = 192;
/// A line longer than this is junk.
const MAX_LINE: usize = 600;
/// Largest clipboard accepted from the host (matches the service's `CLIP_MAX`).
pub const MAX_CLIP: usize = 64 * 1024;

/// CRC-16/CCITT-FALSE.
pub fn crc16(data: &[u8]) -> u16 {
    let mut crc = 0xFFFFu16;
    for &b in data {
        crc ^= (b as u16) << 8;
        for _ in 0..8 { crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 }; }
    }
    crc
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
pub fn b64_encode(d: &[u8]) -> String {
    let mut s = String::with_capacity(d.len().div_ceil(3) * 4);
    for c in d.chunks(3) {
        let n = ((c[0] as u32) << 16) | ((*c.get(1).unwrap_or(&0) as u32) << 8) | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            if k <= c.len() { s.push(B64[((n >> (18 - 6 * k)) & 63) as usize] as char); } else { s.push('='); }
        }
    }
    s
}
pub fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0);
    for ch in s.bytes() {
        let v = match ch { b'A'..=b'Z' => ch - b'A', b'a'..=b'z' => ch - b'a' + 26, b'0'..=b'9' => ch - b'0' + 52, b'+' => 62, b'/' => 63, b'=' => break, _ => return None };
        acc = (acc << 6) | v as u32; bits += 6;
        if bits >= 8 { bits -= 8; out.push((acc >> bits) as u8); acc &= (1 << bits) - 1; }
    }
    Some(out)
}

/// One chunk line, `tag` is `S` or `D`.
pub fn chunk_line(tag: char, i: usize, n: usize, payload: &[u8]) -> String {
    let b = if payload.is_empty() { String::from("-") } else { b64_encode(payload) };
    alloc::format!("NCB1 {} {}/{} {} {:04x}\n", tag, i, n, b, crc16(payload))
}
/// The lines carrying `data` (at least one, so an empty clipboard is transferable).
pub fn chunk_lines(tag: char, data: &[u8]) -> Vec<String> {
    let n = data.len().div_ceil(CHUNK).max(1);
    (0..n).map(|i| chunk_line(tag, i, n, &data[(i * CHUNK).min(data.len())..((i + 1) * CHUNK).min(data.len())])).collect()
}

/// What the platform must do after `feed`.
#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    /// The host sent a complete new clipboard.
    SetClip(Vec<u8>),
}

#[derive(Default)]
pub struct Bridge {
    line: Vec<u8>,
    asm: Vec<u8>,
    next: usize,
    /// Bytes waiting to be written to the host.
    pub tx: Vec<u8>,
    /// Lines of the host that spoke the protocol (for the log / activity).
    pub frames: u32,
}

impl Bridge {
    pub const fn new() -> Bridge { Bridge { line: Vec::new(), asm: Vec::new(), next: 0, tx: Vec::new(), frames: 0 } }

    /// Tell the host the clipboard changed (`len` bytes).
    pub fn announce(&mut self, len: usize) { self.tx.extend_from_slice(alloc::format!("NCB1 C {}\n", len).as_bytes()); }

    /// Consume bytes from the host; `clip` is the current clipboard (for `G`). Replies are queued in `tx`.
    pub fn feed(&mut self, bytes: &[u8], clip: &[u8]) -> Vec<Event> {
        let mut ev = Vec::new();
        for &b in bytes {
            if b == b'\n' || b == b'\r' {
                if !self.line.is_empty() { let l = core::mem::take(&mut self.line); self.handle(&l, clip, &mut ev); }
            } else if self.line.len() < MAX_LINE { self.line.push(b); } else { self.line.clear(); }
        }
        ev
    }

    fn reply(&mut self, s: &str) { self.tx.extend_from_slice(s.as_bytes()); self.tx.push(b'\n'); }

    fn handle(&mut self, line: &[u8], clip: &[u8], ev: &mut Vec<Event>) {
        let Ok(s) = core::str::from_utf8(line) else { return };
        let Some(pos) = s.find("NCB1 ") else { return };              // console noise may precede the frame
        let mut it = s[pos + 5..].split(' ');
        let cmd = it.next().unwrap_or("");
        self.frames += 1;
        match cmd {
            "P" => self.reply("NCB1 R"),
            "G" => { for l in chunk_lines('D', clip) { self.tx.extend_from_slice(l.as_bytes()); } }
            "S" => {
                let (Some(pos), Some(b), Some(crc)) = (it.next(), it.next(), it.next()) else { return };
                let Some((i, n)) = pos.split_once('/').and_then(|(i, n)| Some((i.parse::<usize>().ok()?, n.parse::<usize>().ok()?))) else { return };
                let data = if b == "-" { Some(Vec::new()) } else { b64_decode(b) };
                let ok = data.as_ref().is_some_and(|d| u16::from_str_radix(crc, 16).ok() == Some(crc16(d)));
                if n == 0 || i >= n { return; }
                if !ok { let want = self.next.min(i); self.reply(&alloc::format!("NCB1 N {}", want)); return; }
                let data = data.unwrap();
                if i == 0 { self.asm.clear(); self.next = 0; }
                if i < self.next { self.reply(&alloc::format!("NCB1 A {}", i)); return; }       // a repeated chunk (our ack was lost)
                if i > self.next { self.reply(&alloc::format!("NCB1 N {}", self.next)); return; }
                if self.asm.len() + data.len() > MAX_CLIP { self.asm.clear(); self.next = 0; return; }
                self.asm.extend_from_slice(&data);
                self.next = i + 1;
                self.reply(&alloc::format!("NCB1 A {}", i));
                if i + 1 == n { ev.push(Event::SetClip(core::mem::take(&mut self.asm))); self.next = 0; }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::ToString;

    fn sent(b: &mut Bridge) -> String { String::from_utf8(core::mem::take(&mut b.tx)).unwrap() }
    fn push_all(b: &mut Bridge, data: &[u8], clip: &[u8]) -> Vec<Event> {
        let mut ev = Vec::new();
        for l in chunk_lines('S', data) { ev.extend(b.feed(l.as_bytes(), clip)); }
        ev
    }

    #[test]
    fn crc_and_base64_known_values() {
        assert_eq!(crc16(b"123456789"), 0x29B1);
        assert_eq!(b64_encode(b"Man"), "TWFu");
        assert_eq!(b64_encode(b"Ma"), "TWE=");
        assert_eq!(b64_encode(b"M"), "TQ==");
        for n in 0..40usize { let d: Vec<u8> = (0..n as u32).map(|i| (i * 37 + 11) as u8).collect(); assert_eq!(b64_decode(&b64_encode(&d)).unwrap(), d); }
        assert_eq!(b64_decode("a!b"), None);
    }

    #[test]
    fn a_multi_chunk_clipboard_arrives_whole_and_every_chunk_is_acknowledged() {
        let mut b = Bridge::new();
        let text: Vec<u8> = (0..1000u32).map(|i| b"fn main() { println!(\"hi\"); }\n"[(i % 30) as usize]).collect();
        let ev = push_all(&mut b, &text, b"");
        assert_eq!(ev, [Event::SetClip(text.clone())]);
        let acks = sent(&mut b);
        assert_eq!(acks.lines().count(), 1000usize.div_ceil(CHUNK));
        assert!(acks.starts_with("NCB1 A 0\nNCB1 A 1\n"));
    }

    #[test]
    fn utf8_newlines_tabs_and_an_empty_clipboard_survive() {
        let mut b = Bridge::new();
        let t = "let s = \"héllo → 世界\";\n\tindented\r\nend".as_bytes();
        assert_eq!(push_all(&mut b, t, b""), [Event::SetClip(t.to_vec())]);
        assert_eq!(push_all(&mut b, b"", b""), [Event::SetClip(Vec::new())]);
    }

    #[test]
    fn a_corrupt_chunk_is_refused_and_a_retransmission_completes_the_transfer() {
        let mut b = Bridge::new();
        let data = alloc::vec![b'x'; 400];
        let lines = chunk_lines('S', &data);
        assert_eq!(lines.len(), 3);
        assert!(b.feed(lines[0].as_bytes(), b"").is_empty());
        let mut bad = lines[1].clone().into_bytes(); let k = bad.len() - 8; bad[k] = if bad[k] == b'A' { b'B' } else { b'A' };
        assert!(b.feed(&bad, b"").is_empty());
        assert!(sent(&mut b).ends_with("NCB1 N 1\n"), "the guest asks for chunk 1 again");
        assert!(b.feed(lines[1].as_bytes(), b"").is_empty());
        assert_eq!(b.feed(lines[2].as_bytes(), b""), [Event::SetClip(data)]);
    }

    #[test]
    fn a_repeated_chunk_is_acknowledged_again_and_a_gap_is_reported() {
        let mut b = Bridge::new();
        let data = alloc::vec![7u8; 500];
        let l = chunk_lines('S', &data);
        b.feed(l[0].as_bytes(), b""); b.feed(l[1].as_bytes(), b""); sent(&mut b);
        b.feed(l[1].as_bytes(), b"");                                  // the ack was lost, the host repeats
        assert_eq!(sent(&mut b), "NCB1 A 1\n");
        b.feed(l[2].as_bytes(), b"");                                  // chunk 2 of 3 is the last: complete
        let mut b2 = Bridge::new();
        b2.feed(l[0].as_bytes(), b""); sent(&mut b2);
        assert!(b2.feed(l[2].as_bytes(), b"").is_empty());             // chunk 1 skipped
        assert_eq!(sent(&mut b2), "NCB1 N 1\n");
    }

    #[test]
    fn a_new_transfer_replaces_an_abandoned_one() {
        let mut b = Bridge::new();
        let l = chunk_lines('S', &alloc::vec![1u8; 500]);
        b.feed(l[0].as_bytes(), b"");                                  // abandoned after chunk 0
        assert_eq!(push_all(&mut b, b"fresh", b""), [Event::SetClip(b"fresh".to_vec())]);
    }

    #[test]
    fn console_noise_around_frames_is_ignored() {
        let mut b = Bridge::new();
        let mut input = Vec::new();
        input.extend_from_slice(b"\x1b[2J garbage\nnot a frame\nNCB1 bogus\nNCB1 S x/y z\n");
        input.extend_from_slice(b"\x1b[0mNCB1 P\r\n");                // frame after escape codes on the same line
        input.extend_from_slice(&alloc::vec![b'A'; 2000]);              // an over-long line with no newline
        input.extend_from_slice(b"\nNCB1 P\n");
        assert!(b.feed(&input, b"").is_empty());
        assert_eq!(sent(&mut b), "NCB1 R\nNCB1 R\n");
    }

    #[test]
    fn frames_split_across_reads_are_reassembled() {
        let mut b = Bridge::new();
        let l = chunk_lines('S', b"split me").remove(0);
        let mut ev = Vec::new();
        for c in l.as_bytes().chunks(5) { ev.extend(b.feed(c, b"")); }
        assert_eq!(ev, [Event::SetClip(b"split me".to_vec())]);
    }

    #[test]
    fn get_returns_the_clipboard_in_checksummed_chunks_and_announce_reports_changes() {
        let mut b = Bridge::new();
        let clip: Vec<u8> = (0..500u32).map(|i| (i % 251) as u8).collect();
        b.feed(b"NCB1 G\n", &clip);
        let out = sent(&mut b);
        let mut got = Vec::new();
        for (k, l) in out.lines().enumerate() {
            let f: Vec<&str> = l.split(' ').collect();
            assert_eq!((f[0], f[1]), ("NCB1", "D"));
            assert_eq!(f[2], alloc::format!("{}/{}", k, 3));
            let d = b64_decode(f[3]).unwrap();
            assert_eq!(u16::from_str_radix(f[4], 16).unwrap(), crc16(&d));
            got.extend(d);
        }
        assert_eq!(got, clip);
        b.announce(42);
        assert_eq!(sent(&mut b), "NCB1 C 42\n");
        b.feed(b"NCB1 G\n", b"");
        assert_eq!(sent(&mut b), "NCB1 D 0/1 - ffff\n");
        assert_eq!(chunk_line('D', 0, 1, b"").to_string(), "NCB1 D 0/1 - ffff\n");
    }

    #[test]
    fn a_clipboard_over_the_limit_is_dropped() {
        let mut b = Bridge::new();
        let big = alloc::vec![b'z'; MAX_CLIP + 1];
        assert!(push_all(&mut b, &big, b"").is_empty());
    }
}
