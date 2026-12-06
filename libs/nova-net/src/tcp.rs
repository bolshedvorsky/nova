//! TCP (RFC 9293), the client side Nova needs: connect, send, receive, close. Deliberately small: one unacknowledged
//! segment at a time when sending (stop and wait), only in-order data accepted when receiving (the peer sends the rest
//! again), no listening, no TIME-WAIT. Blocking calls poll the stack until their deadline.
use crate::stack::{Link, NetError, Stack};
use crate::wire::*;
use alloc::collections::VecDeque;
use alloc::vec::Vec;

pub const PROTO_TCP: u8 = 6;
pub const FIN: u8 = 1;
pub const SYN: u8 = 2;
pub const RST: u8 = 4;
pub const PSH: u8 = 8;
pub const ACK: u8 = 16;
/// Largest payload of a segment on Ethernet.
pub const MSS: usize = 1460;
/// Receive buffer of a connection: the largest window we offer.
pub const WINDOW: usize = 32 * 1024;
/// Connections at once.
pub const MAX_CONNS: usize = 8;
const RETRY_MS: u64 = 1000;
/// A connection no call has asked about for this long belongs to a program that is gone (`reap`).
pub const ABANDONED_MS: u64 = 30_000;

#[derive(Debug, PartialEq, Eq)]
pub struct Segment<'a> { pub src_port: u16, pub dst_port: u16, pub seq: u32, pub ack: u32, pub flags: u8, pub window: u16, pub data: &'a [u8] }

fn pseudo(src: Ip, dst: Ip, len: usize) -> u32 { sum16(sum16(0, &src.0), &dst.0) + PROTO_TCP as u32 + len as u32 }

pub fn parse<'a>(src: Ip, dst: Ip, b: &'a [u8]) -> Option<Segment<'a>> {
    if b.len() < 20 || finish(sum16(pseudo(src, dst, b.len()), b)) != 0 { return None; }
    let head = (b[12] >> 4) as usize * 4;
    if head < 20 || head > b.len() { return None; }
    let be16 = |i: usize| u16::from_be_bytes([b[i], b[i + 1]]);
    let be32 = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    Some(Segment { src_port: be16(0), dst_port: be16(2), seq: be32(4), ack: be32(8), flags: b[13] & 0x3f, window: be16(14), data: &b[head..] })
}

/// A segment; a SYN carries the MSS option.
pub fn build(src: Ip, dst: Ip, s: &Segment) -> Vec<u8> {
    let head = if s.flags & SYN != 0 { 24 } else { 20 };
    let mut b = Vec::with_capacity(head + s.data.len());
    b.extend_from_slice(&s.src_port.to_be_bytes()); b.extend_from_slice(&s.dst_port.to_be_bytes());
    b.extend_from_slice(&s.seq.to_be_bytes()); b.extend_from_slice(&s.ack.to_be_bytes());
    b.extend_from_slice(&[(head as u8 / 4) << 4, s.flags]); b.extend_from_slice(&s.window.to_be_bytes());
    b.extend_from_slice(&[0, 0, 0, 0]);                              // checksum, urgent pointer
    if head == 24 { b.extend_from_slice(&[2, 4]); b.extend_from_slice(&(MSS as u16).to_be_bytes()); }
    b.extend_from_slice(s.data);
    let c = finish(sum16(pseudo(src, dst, b.len()), &b)); b[16..18].copy_from_slice(&c.to_be_bytes());
    b
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State { SynSent, Established, Reset }

pub struct Conn {
    pub peer: Ip, pub peer_port: u16, pub port: u16, pub state: State,
    /// next sequence number we send, oldest not yet acknowledged, next we expect
    snd_nxt: u32, snd_una: u32, rcv_nxt: u32,
    peer_window: u16,
    pub peer_closed: bool,
    pub rx: VecDeque<u8>,
    /// when its owner last called (the link's clock)
    used: u64,
}

impl Conn {
    fn window(&self) -> u16 { (WINDOW - self.rx.len()) as u16 }
}

impl<L: Link> Stack<L> {
    fn tcp_emit(&mut self, i: usize, seq: u32, flags: u8, data: &[u8]) -> Result<(), NetError> {
        let c = self.conns[i].as_ref().ok_or(NetError::Reset)?;
        let s = Segment { src_port: c.port, dst_port: c.peer_port, seq, ack: if flags & ACK != 0 { c.rcv_nxt } else { 0 }, flags, window: c.window(), data };
        let peer = c.peer;
        let b = build(self.ip(), peer, &s);
        self.send_to(peer, PROTO_TCP, 64, &b, RETRY_MS)
    }

    /// A segment for our address arrived.
    pub(crate) fn tcp_input(&mut self, mac: Mac, src: Ip, payload: &[u8]) {
        let me = self.ip();
        let Some(s) = parse(src, me, payload) else { self.stats.rx_bad += 1; return };
        let found = self.conns.iter().position(|c| c.as_ref().is_some_and(|c| c.peer == src && c.peer_port == s.src_port && c.port == s.dst_port));
        let Some(i) = found else {
            // nobody here: say so, so that the other end does not wait
            if s.flags & RST == 0 {
                let len = s.data.len() as u32 + (s.flags & SYN != 0) as u32 + (s.flags & FIN != 0) as u32;
                let r = Segment { src_port: s.dst_port, dst_port: s.src_port, seq: if s.flags & ACK != 0 { s.ack } else { 0 },
                                  ack: s.seq.wrapping_add(len), flags: RST | ACK, window: 0, data: &[] };
                let b = build(me, src, &r);
                let _ = self.send_ip(mac, me, src, PROTO_TCP, &b);
            }
            return;
        };
        self.touched = Some(i);
        let c = self.conns[i].as_mut().unwrap();
        if s.flags & RST != 0 { c.state = State::Reset; return; }
        if c.state == State::SynSent {
            if s.flags & (SYN | ACK) != SYN | ACK || s.ack != c.snd_nxt { return; }
            c.rcv_nxt = s.seq.wrapping_add(1); c.snd_una = s.ack; c.peer_window = s.window; c.state = State::Established;
            let seq = c.snd_nxt;
            let _ = self.tcp_emit(i, seq, ACK, &[]);
            return;
        }
        if s.flags & ACK != 0 {
            let advance = s.ack.wrapping_sub(c.snd_una);
            if advance <= c.snd_nxt.wrapping_sub(c.snd_una) { c.snd_una = s.ack; c.peer_window = s.window; }
        }
        let mut answer = false;
        if !s.data.is_empty() {
            answer = true;                                            // also for data we do not take: ask for what we expect
            if s.seq == c.rcv_nxt && !c.peer_closed {
                let n = s.data.len().min(WINDOW - c.rx.len());
                c.rx.extend(&s.data[..n]);
                c.rcv_nxt = c.rcv_nxt.wrapping_add(n as u32);
            }
        }
        if s.flags & FIN != 0 {
            answer = true;
            if s.seq.wrapping_add(s.data.len() as u32) == c.rcv_nxt && !c.peer_closed { c.rcv_nxt = c.rcv_nxt.wrapping_add(1); c.peer_closed = true; }
        }
        if answer { let seq = c.snd_nxt; let _ = self.tcp_emit(i, seq, ACK, &[]); }
    }

    /// Open a connection; the handle for the other calls.
    pub fn tcp_connect(&mut self, peer: Ip, peer_port: u16, isn: u32, timeout_ms: u64) -> Result<usize, NetError> {
        if self.lease.is_none() { return Err(NetError::NotConfigured); }
        let i = match self.conns.iter().position(|c| c.is_none()) {
            Some(i) => i,
            None if self.conns.len() < MAX_CONNS => { self.conns.push(None); self.conns.len() - 1 }
            None => return Err(NetError::NoSocket),
        };
        let port = 49152 + (isn.wrapping_add(i as u32 * 97) % 16000) as u16;
        let now = self.link.now_ms();
        self.conns[i] = Some(Conn { peer, peer_port, port, state: State::SynSent, snd_nxt: isn.wrapping_add(1), snd_una: isn,
                                    rcv_nxt: 0, peer_window: 0, peer_closed: false, rx: VecDeque::new(),
                                    used: now });
        let deadline = self.link.now_ms() + timeout_ms;
        let r = self.tcp_wait(i, deadline, |s| s.tcp_emit(i, isn, SYN, &[]), |c| c.state == State::Established);
        if let Err(e) = r { self.conns[i] = None; return Err(e); }
        Ok(i)
    }

    /// Poll until `done`, calling `again` at the start and once a second (retransmission).
    fn tcp_wait(&mut self, i: usize, deadline: u64, mut again: impl FnMut(&mut Self) -> Result<(), NetError>,
                done: impl Fn(&Conn) -> bool) -> Result<(), NetError> {
        let mut next = 0;
        loop {
            let c = self.conns.get(i).and_then(|c| c.as_ref()).ok_or(NetError::Reset)?;
            if done(c) { return Ok(()); }
            if c.state == State::Reset { return Err(NetError::Reset); }
            let now = self.link.now_ms();
            if now >= deadline { return Err(NetError::Timeout); }
            if now >= next { again(self)?; next = now + RETRY_MS; }
            self.poll();
        }
    }

    /// Send up to one segment of `data` and wait until it is acknowledged; how much was taken.
    pub fn tcp_send(&mut self, i: usize, data: &[u8], timeout_ms: u64) -> Result<usize, NetError> {
        self.tcp_used(i);
        let deadline = self.link.now_ms() + timeout_ms;
        let c = self.conns.get(i).and_then(|c| c.as_ref()).ok_or(NetError::Reset)?;
        if c.state != State::Established { return Err(NetError::Reset); }
        if data.is_empty() { return Ok(0); }
        let seq = c.snd_una;
        // a closed window is probed with one byte
        let n = data.len().min(MSS).min((c.peer_window as usize).max(1));
        let end = seq.wrapping_add(n as u32);
        self.conns[i].as_mut().unwrap().snd_nxt = end;
        let r = self.tcp_wait(i, deadline, |s| s.tcp_emit(i, seq, ACK | PSH, &data[..n]), |c| c.snd_una != seq);
        let c = self.conns.get_mut(i).and_then(|c| c.as_mut()).ok_or(NetError::Reset)?;
        let taken = c.snd_una.wrapping_sub(seq) as usize;
        c.snd_nxt = c.snd_una;                                        // what was not taken is offered again by the caller
        if taken > 0 { Ok(taken.min(n)) } else { r.map(|_| 0) }
    }

    /// Received bytes into `buf`: their number, 0 when the peer has closed and everything was read.
    pub fn tcp_recv(&mut self, i: usize, buf: &mut [u8], timeout_ms: u64) -> Result<usize, NetError> {
        self.tcp_used(i);
        let deadline = self.link.now_ms() + timeout_ms;
        loop {
            let c = self.conns.get_mut(i).and_then(|c| c.as_mut()).ok_or(NetError::Reset)?;
            if !c.rx.is_empty() {
                let was = c.window() as usize;
                let n = buf.len().min(c.rx.len());
                for (d, s) in buf.iter_mut().zip(c.rx.drain(..n)) { *d = s; }
                // the window had (nearly) closed: tell the peer it is open again
                if was < MSS && c.window() as usize >= MSS { let seq = c.snd_nxt; let _ = self.tcp_emit(i, seq, ACK, &[]); }
                return Ok(n);
            }
            if c.peer_closed { return Ok(0); }
            if c.state == State::Reset { return Err(NetError::Reset); }
            if self.link.now_ms() >= deadline { return Err(NetError::Timeout); }
            self.poll();
        }
    }

    fn tcp_used(&mut self, i: usize) {
        let now = self.link.now_ms();
        if let Some(c) = self.conns.get_mut(i).and_then(|c| c.as_mut()) { c.used = now; }
    }

    /// Drop the connections nobody has called about for `ABANDONED_MS` (a program ended by Ctrl-C never closes its
    /// own), telling the other end with a reset. Never waits.
    pub fn tcp_reap(&mut self) {
        let now = self.link.now_ms();
        for i in 0..self.conns.len() {
            let Some(c) = self.conns[i].as_ref() else { continue };
            if now.saturating_sub(c.used) < ABANDONED_MS { continue; }
            if c.state == State::Established {
                // only if the hardware address is at hand: asking for it would wait
                if let Ok(hop) = self.next_hop(c.peer) {
                    if let Some(mac) = self.arp_cache().iter().find(|e| e.0 == hop).map(|e| e.1) {
                        let s = Segment { src_port: c.port, dst_port: c.peer_port, seq: c.snd_nxt, ack: c.rcv_nxt, flags: RST | ACK, window: 0, data: &[] };
                        let (me, peer) = (self.ip(), c.peer);
                        let b = build(me, peer, &s);
                        let _ = self.send_ip(mac, me, peer, PROTO_TCP, &b);
                    }
                }
            }
            self.conns[i] = None;
        }
    }

    /// Close: send FIN, wait a little for its acknowledgement, forget the connection.
    pub fn tcp_close(&mut self, i: usize) {
        let Some(c) = self.conns.get_mut(i).and_then(|c| c.as_mut()) else { return };
        if c.state == State::Established {
            let seq = c.snd_nxt;
            c.snd_nxt = seq.wrapping_add(1);
            let end = c.snd_nxt;
            let deadline = self.link.now_ms() + 2000;
            let _ = self.tcp_wait(i, deadline, |s| s.tcp_emit(i, seq, FIN | ACK, &[]), |c| c.snd_una == end);
        }
        self.conns[i] = None;
    }
}
