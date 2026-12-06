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
pub const MAX_LISTENERS: usize = 4;
/// Bytes that may be unacknowledged at once (our congestion window: fixed, small, safe on a LAN).
pub const CWND: usize = 8 * MSS;
/// Bytes one `tcp_send` call takes at most.
pub const SEND_BURST: usize = 64 * 1024;
const RETRY_MS: u64 = 1000;
/// A connection no call has asked about for this long belongs to a program that is gone (`reap`).
pub const ABANDONED_MS: u64 = 30_000;
/// A listener whose program has not waited for a connection (or served one) for this long is dropped: a program ended by
/// Ctrl-C cannot give its port back.
pub const LISTENER_IDLE_MS: u64 = 8_000;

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
pub enum State { SynSent, Established, Reset,
    /// a connection to a listener whose SYN was answered; the handshake is not finished
    SynRcvd }

pub struct Conn {
    pub peer: Ip, pub peer_port: u16, pub port: u16, pub state: State,
    /// next sequence number we send, oldest not yet acknowledged, next we expect
    snd_nxt: u32, snd_una: u32, rcv_nxt: u32,
    peer_window: u16,
    pub peer_closed: bool,
    pub rx: VecDeque<u8>,
    /// when its owner last called (the link's clock)
    used: u64,
    /// the listener it arrived at, until `tcp_accept` hands it out
    pub listener: Option<usize>,
    /// the listener it came from, for good: using the connection keeps the listener alive
    parent: Option<usize>,
}

/// A port being listened on.
pub struct Listener { pub port: u16, used: u64 }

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
        // a neighbour's hardware address is known from its frame: answering must not wait to ask for it
        if let Some(l) = self.lease.as_ref() { if src.same_net(l.ip, l.mask) { self.learn_neighbour(src, mac); } }
        let found = self.conns.iter().position(|c| c.as_ref().is_some_and(|c| c.peer == src && c.peer_port == s.src_port && c.port == s.dst_port));
        let Some(i) = found else {
            if s.flags & (SYN | ACK | RST) == SYN && self.accept_syn(mac, src, &s) { return; }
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
        if c.state == State::SynRcvd {
            if s.flags & SYN != 0 { let seq = c.snd_una; let _ = self.tcp_emit_via(i, mac, seq, SYN | ACK); return; }      // our SYN-ACK was lost
            if s.flags & ACK == 0 || s.ack != c.snd_nxt { return; }
            c.state = State::Established; c.snd_una = s.ack; c.peer_window = s.window;
            // the same segment may carry the first data: go on below
        } else if c.state == State::SynSent {
            if s.flags & (SYN | ACK) != SYN | ACK || s.ack != c.snd_nxt { return; }
            c.rcv_nxt = s.seq.wrapping_add(1); c.snd_una = s.ack; c.peer_window = s.window; c.state = State::Established;
            let seq = c.snd_nxt;
            let _ = self.tcp_emit(i, seq, ACK, &[]);
            return;
        }
        let c = self.conns[i].as_mut().unwrap();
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

    /// Our answer to a SYN from `peer` for a port somebody listens on: a connection in SynRcvd and a SYN-ACK. False when
    /// nobody listens or there is no free slot.
    fn accept_syn(&mut self, mac: Mac, peer: Ip, s: &Segment) -> bool {
        let Some(l) = self.listeners.iter().position(|l| l.as_ref().is_some_and(|l| l.port == s.dst_port)) else { return false };
        let i = match self.conns.iter().position(|c| c.is_none()) {
            Some(i) => i,
            None if self.conns.len() < MAX_CONNS => { self.conns.push(None); self.conns.len() - 1 }
            None => return false,
        };
        let now = self.link.now_ms();
        let isn = (now as u32).wrapping_mul(2654435761) ^ (u32::from(s.src_port) << 16) ^ s.seq;
        self.conns[i] = Some(Conn { peer, peer_port: s.src_port, port: s.dst_port, state: State::SynRcvd, snd_nxt: isn.wrapping_add(1), snd_una: isn,
                                    rcv_nxt: s.seq.wrapping_add(1), peer_window: s.window, peer_closed: false, rx: VecDeque::new(), used: now, listener: Some(l), parent: Some(l) });
        let _ = self.tcp_emit_via(i, mac, isn, SYN | ACK);
        true
    }

    /// A segment without data to the hardware address `mac` (the one the peer's frame came from).
    fn tcp_emit_via(&mut self, i: usize, mac: Mac, seq: u32, flags: u8) -> Result<(), NetError> {
        let c = self.conns[i].as_ref().ok_or(NetError::Reset)?;
        let s = Segment { src_port: c.port, dst_port: c.peer_port, seq, ack: c.rcv_nxt, flags, window: c.window(), data: &[] };
        let (me, peer) = (self.ip(), c.peer);
        let b = build(me, peer, &s);
        self.send_ip(mac, me, peer, PROTO_TCP, &b)
    }

    /// Listen on `port`: the listener's handle.
    pub fn tcp_listen(&mut self, port: u16) -> Result<usize, NetError> {
        if self.lease.is_none() { return Err(NetError::NotConfigured); }
        if self.listeners.iter().flatten().any(|l| l.port == port) { return Err(NetError::InUse); }
        let used = self.link.now_ms();
        match self.listeners.iter().position(|l| l.is_none()) {
            Some(i) => { self.listeners[i] = Some(Listener { port, used }); Ok(i) }
            None if self.listeners.len() < MAX_LISTENERS => { self.listeners.push(Some(Listener { port, used })); Ok(self.listeners.len() - 1) }
            None => Err(NetError::NoSocket),
        }
    }

    pub fn tcp_unlisten(&mut self, l: usize) {
        if let Some(slot) = self.listeners.get_mut(l) { *slot = None; }
        // connections that arrived and were not taken are dropped
        for c in self.conns.iter_mut() { if c.as_ref().is_some_and(|c| c.listener == Some(l)) { *c = None; } }
    }

    /// Wait for a connection to listener `l` to be complete: its handle, or Timeout.
    pub fn tcp_accept(&mut self, l: usize, timeout_ms: u64) -> Result<usize, NetError> {
        let now = self.link.now_ms();
        let deadline = now + timeout_ms;
        loop {
            let now = self.link.now_ms();
            match self.listeners.get_mut(l) { Some(Some(x)) => x.used = now, _ => return Err(NetError::Reset) }
            if let Some(i) = self.conns.iter().position(|c| c.as_ref().is_some_and(|c| c.listener == Some(l) && c.state != State::SynRcvd)) {
                let c = self.conns[i].as_mut().unwrap();
                c.listener = None; c.used = now;
                return Ok(i);
            }
            if now >= deadline { return Err(NetError::Timeout); }
            self.poll();
        }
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
                                    used: now, listener: None, parent: None });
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

    /// Send `data` (up to `SEND_BURST` bytes at a time): several segments may be on their way before the first is
    /// acknowledged (as many as the peer's window and `CWND` allow); what is not acknowledged within a second is sent
    /// again from the first missing byte (go back N). Returns how many bytes the peer has acknowledged; fewer than
    /// `data.len()` means the caller offers the rest again.
    pub fn tcp_send(&mut self, i: usize, data: &[u8], timeout_ms: u64) -> Result<usize, NetError> {
        self.tcp_used(i);
        let deadline = self.link.now_ms() + timeout_ms;
        let c = self.conns.get(i).and_then(|c| c.as_ref()).ok_or(NetError::Reset)?;
        if c.state != State::Established { return Err(NetError::Reset); }
        if data.is_empty() { return Ok(0); }
        let base = c.snd_una;
        let total = data.len().min(SEND_BURST);
        let mut sent = 0usize;                                         // bytes of `data` put on the wire (from the start)
        let mut last_progress = self.link.now_ms();
        let mut acked = 0usize;
        loop {
            let c = self.conns.get_mut(i).and_then(|c| c.as_mut()).ok_or(NetError::Reset)?;
            if c.state == State::Reset { return Err(NetError::Reset); }
            let now_acked = (c.snd_una.wrapping_sub(base) as usize).min(total);
            if now_acked > acked { acked = now_acked; last_progress = self.link.now_ms(); }
            if acked >= total { break; }
            let now = self.link.now_ms();
            if now >= deadline { break; }
            if now >= last_progress + RETRY_MS { sent = acked; last_progress = now; self.tcp_resends += 1; }          // lost: from the first missing byte
            // fill the window: what the peer allows and the burst cap
            let allowed = (c.peer_window as usize).min(CWND);
            let mut emit = Vec::new();
            while sent < total && sent - acked < allowed.max(usize::from(sent == acked)) {
                let room = allowed.saturating_sub(sent - acked).max(usize::from(sent == acked));   // a closed window is probed with one byte
                let n = (total - sent).min(MSS).min(room);
                if n == 0 { break; }
                emit.push((sent, n));
                sent += n;
            }
            c.snd_nxt = base.wrapping_add(sent as u32);
            for (off, n) in emit {
                let seq = base.wrapping_add(off as u32);
                self.tcp_emit(i, seq, ACK | PSH, &data[off..off + n])?;
            }
            self.poll();
        }
        let c = self.conns.get_mut(i).and_then(|c| c.as_mut()).ok_or(NetError::Reset)?;
        c.snd_nxt = c.snd_una;                                         // unacknowledged bytes are offered again by the caller
        if acked > 0 { Ok(acked) } else { Err(NetError::Timeout) }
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
        let mut parent = None;
        if let Some(c) = self.conns.get_mut(i).and_then(|c| c.as_mut()) { c.used = now; parent = c.parent; }
        if let Some(Some(l)) = parent.map(|p| self.listeners.get_mut(p)) { if let Some(l) = l { l.used = now; } }
    }

    /// Drop the connections nobody has called about for `ABANDONED_MS` (a program ended by Ctrl-C never closes its
    /// own), telling the other end with a reset. Never waits.
    pub fn tcp_reap(&mut self) {
        let now = self.link.now_ms();
        for l in 0..self.listeners.len() {
            if self.listeners[l].as_ref().is_some_and(|x| now.saturating_sub(x.used) >= LISTENER_IDLE_MS) { self.tcp_unlisten(l); }
        }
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
