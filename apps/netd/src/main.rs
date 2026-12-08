//! netd: the network service, resident. Started once (by `net up`, or `netd` at the prompt), its entry point registers
//! the `net` service and an idle hook and returns; the image stays in memory (a boot service driver, see build.rs).
//! From then on it owns the first network device: it keeps the address the DHCP server gave, the ARP cache and the
//! counters between programs, and while the kernel waits it answers ARP and pings for its address.
//! Entry status: 0 registered, 1 not usable or already loaded (the firmware then unloads the image).
#![no_std]
#![no_main]
extern crate alloc;

use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use nova_kbase::Global;
use nova_net::stack::{Incoming, LeaseEvent, Probe};
use nova_net::tcp::{State, MAX_CONNS};
use nova_net::{dns, Ip, Link, Mac, NetError, Stack};
use nova_rt::net::{net_devices, NetDevice};
use nova_rt::{nova_main, println};
use nova_sys::net::*;

/// What the background lease work did, logged by the next call from a program (a hook does not call the log service).
static LEASE_EVENTS: AtomicU32 = AtomicU32::new(0);
fn note(e: LeaseEvent) { LEASE_EVENTS.fetch_or(1 << e as u32, Relaxed); }
fn log_lease_events() {
    let ev = LEASE_EVENTS.swap(0, Relaxed);
    if ev & (1 << LeaseEvent::Renewed as u32) != 0 { log(3, "net: lease renewed in the background"); }
    if ev & (1 << LeaseEvent::Dropped as u32) != 0 { log(1, "net: the server refused the renewal: address dropped"); }
    if ev & (1 << LeaseEvent::GaveUp as u32) != 0 { log(2, "net: no answer to the lease renewal, will ask again"); }
}

/// Traffic not yet counted for a program (`flush`).
static RECEIVED: AtomicU64 = AtomicU64::new(0);
static SENT: AtomicU64 = AtomicU64::new(0);
/// Frames of a connection handled in the background, (received, sent): counted for its program at its next call.
static HELD: [(AtomicU64, AtomicU64); MAX_CONNS] = [const { (AtomicU64::new(0), AtomicU64::new(0)) }; MAX_CONNS];

/// The held traffic of a connection that has just been handed out belongs to the program that accepted it.
fn claim_into(rx: &AtomicU64, tx: &AtomicU64) {
    RECEIVED.fetch_add(rx.swap(0, Relaxed), Relaxed);
    SENT.fetch_add(tx.swap(0, Relaxed), Relaxed);
}

/// Hand the held traffic of connection `handle` to the call in progress (`flush` then counts it).
fn claim(handle: usize) {
    if let Some((rx, tx)) = HELD.get(handle) {
        RECEIVED.fetch_add(rx.swap(0, Relaxed), Relaxed);
        SENT.fetch_add(tx.swap(0, Relaxed), Relaxed);
    }
}

/// Count the traffic for the program on whose behalf it moved. `acct` ends that program when Ctrl-C is pending, so it
/// is only called once nothing of the stack is borrowed or marked busy.
/// `system`: the traffic of the background work, which belongs to no program.
fn flush(system: bool) {
    let (rx, tx) = if system { (4, 5) } else { (2, 3) };
    nova_rt::svc::acct(rx, RECEIVED.swap(0, Relaxed));
    nova_rt::svc::acct(tx, SENT.swap(0, Relaxed));
}

/// The firmware device as the stack's link.
struct Snp { dev: NetDevice, mac: Mac }
impl Link for Snp {
    fn mac(&self) -> Mac { self.mac }
    fn send(&mut self, frame: &[u8]) -> bool {
        let ok = self.dev.send(frame) == nova_sys::SUCCESS;
        if ok { SENT.fetch_add(frame.len() as u64, Relaxed); }
        ok
    }
    fn recv(&mut self, buf: &mut [u8]) -> Option<usize> {
        let n = self.dev.recv(buf).ok()?;
        RECEIVED.fetch_add(n as u64, Relaxed);
        Some(n)
    }
    fn now_ms(&mut self) -> u64 { nova_rt::ms() }
}

static STACK: Global<Option<Stack<Snp>>> = Global::new(None);
/// Set while a call is inside the stack: the idle hook then stays out (and a nested call is refused).
static BUSY: AtomicBool = AtomicBool::new(false);
static IDLE_ROUNDS: AtomicU64 = AtomicU64::new(0);
/// Name server answers, only touched inside the stack (`configured`, `exclusive`).
static DNS: Global<dns::Cache> = Global::new(dns::Cache::new());

fn log(level: usize, msg: &str) { nova_rt::log::write("app", level, msg); }

/// Run `f` on the stack unless another call is inside it.
fn exclusive<R>(busy: R, f: impl FnOnce(&mut Option<Stack<Snp>>) -> R) -> R { enter(false, busy, f) }
fn enter<R>(system: bool, busy: R, f: impl FnOnce(&mut Option<Stack<Snp>>) -> R) -> R {
    if BUSY.swap(true, Relaxed) { return busy; }
    let r = STACK.with(f);
    BUSY.store(false, Relaxed);
    flush(system);
    if !system { log_lease_events(); }
    r
}

/// `exclusive` on a configured stack.
fn configured(f: impl FnOnce(&mut Stack<Snp>) -> i32) -> i32 {
    exclusive(NET_BUSY, |slot| match slot.as_mut().filter(|s| s.lease.is_some()) { Some(s) => f(s), None => NET_DOWN })
}
fn addr(ip: u32) -> Ip { Ip(ip.to_be_bytes()) }

fn code(e: NetError) -> i32 {
    match e { NetError::Link => NET_LINK, NetError::Timeout => NET_TIMEOUT, NetError::Refused => NET_REFUSED, NetError::NotConfigured => NET_DOWN,
              NetError::Reset => NET_RESET, NetError::NoSocket => NET_NO_SOCKET, NetError::InUse => NET_IN_USE }
}

fn xid(mac: Mac) -> u32 {
    let mut r = [0u8; 4];
    nova_rt::svc::entropy(&mut r);
    u32::from_ne_bytes(r) ^ (nova_rt::ms() as u32).wrapping_mul(2654435761) ^ u32::from_be_bytes([mac.0[2], mac.0[3], mac.0[4], mac.0[5]])
}

/// The first network device that is a NIC (not a copy on the firmware stack's child handles), taken and started.
fn open_device() -> Result<Stack<Snp>, i32> {
    let mut devs = net_devices();
    if devs.is_empty() { nova_rt::devices::connect_all(); devs = net_devices(); }
    let Some(mut dev) = devs.into_iter().find(|d| nova_net::device::is_nic(&d.path())) else { return Err(NET_NO_DEVICE) };
    let st = dev.take();
    if st != nova_sys::SUCCESS { log(2, &format!("net: could not open the device alone (0x{:x}); sharing it with the firmware", st)); }
    let st = dev.up();
    if st != nova_sys::SUCCESS { log(1, &format!("net: the device did not start (0x{:x})", st)); return Err(NET_DEVICE); }
    let Some(info) = dev.info() else { return Err(NET_DEVICE) };
    let mac = Mac(info.mac);
    log(3, &format!("net: device {} up", mac));
    Ok(Stack::new(Snp { dev, mac }))
}

unsafe extern "efiapi" fn up(timeout_ms: u32) -> i32 {
    exclusive(NET_BUSY, |slot| {
        if slot.is_none() { match open_device() { Ok(s) => *slot = Some(s), Err(e) => return e } }
        let s = slot.as_mut().unwrap();
        DNS.with(|c| c.clear());                                      // possibly another network
        let x = xid(s.mac);
        let r = if s.lease.is_some() { s.renew(x, timeout_ms as u64).or_else(|_| s.dhcp(x ^ 1, timeout_ms as u64)) } else { s.dhcp(x, timeout_ms as u64) };
        match r {
            Ok(l) => { log(3, &format!("net: address {}/{} router {} lease {} s", l.ip, l.mask.prefix_len(), l.router.unwrap_or(Ip::ZERO), l.lease_secs)); NET_OK }
            Err(e) => { log(1, &format!("net: dhcp: {:?}", e)); code(e) }
        }
    })
}

unsafe extern "efiapi" fn down() {
    exclusive((), |slot| { DNS.with(|c| c.clear()); if slot.take().is_some() { log(3, "net: down, device given back"); } });   // dropping it gives the device back
}

unsafe extern "efiapi" fn status(out: *mut NetStatus) -> i32 {
    if out.is_null() { return NET_DOWN; }
    exclusive(NET_BUSY, |slot| {
        let mut st = NetStatus { idle_rounds: IDLE_ROUNDS.load(Relaxed), ..Default::default() };
        if let Some(s) = slot.as_mut() {
            st.mac = s.mac.0;
            let t = s.stats;
            (st.rx, st.tx, st.rx_bad, st.arp_answered, st.echo_answered) = (t.rx, t.tx, t.rx_bad, t.arp_answered, t.echo_answered);
            if let Some(l) = s.lease.clone() {
                st.up = 1;
                (st.ip, st.mask, st.server) = (l.ip.0, l.mask.0, l.server.0);
                st.router = l.router.unwrap_or(Ip::ZERO).0;
                st.dns = l.dns.first().copied().unwrap_or(Ip::ZERO).0;
                st.lease_secs = l.lease_secs;
                st.lease_age_secs = (s.link.now_ms().saturating_sub(s.lease_at) / 1000) as u32;
            }
        }
        // SAFETY: the caller's struct, checked for null above.
        unsafe { *out = st; }
        NET_OK
    })
}

unsafe extern "efiapi" fn ping(ip: u32, seq: u16, timeout_ms: u32, rtt_ms: *mut u32) -> i32 {
    exclusive(NET_BUSY, |slot| {
        let Some(s) = slot.as_mut().filter(|s| s.lease.is_some()) else { return NET_DOWN };
        if s.renew_due() {
            let x = xid(s.mac);
            match s.renew(x, 3000) { Ok(_) => log(3, "net: lease renewed"), Err(e) => log(2, &format!("net: renewal: {:?}", e)) }
            if s.lease.is_none() { return NET_DOWN; }
        }
        let id = (nova_rt::ms() as u16) | 1;
        match s.ping(Ip(ip.to_be_bytes()), id, seq, timeout_ms as u64) {
            Ok(ms) => { if !rtt_ms.is_null() { unsafe { *rtt_ms = ms as u32; } } NET_OK }
            Err(e) => code(e),
        }
    })
}

/// Background work while the kernel waits: handle what arrived (answer ARP and pings). Never blocks.
unsafe extern "efiapi" fn idle() {
    enter(true, (), |slot| {
        let Some(s) = slot.as_mut() else { return };
        for _ in 0..32 {
            let before = (RECEIVED.load(Relaxed), SENT.load(Relaxed));
            s.touched = None;
            match s.poll() {
                None => break,
                Some(Incoming::Udp { src_port: 67, dst_port: 68, payload, .. }) => { if let Some(e) = s.renewal_reply(&payload) { note(e); } }
                Some(_) => {}
            }
            let Some((rx, tx)) = s.touched.and_then(|i| HELD.get(i)) else { continue };
            rx.fetch_add(RECEIVED.load(Relaxed) - before.0, Relaxed);
            tx.fetch_add(SENT.load(Relaxed) - before.1, Relaxed);
            RECEIVED.store(before.0, Relaxed);
            SENT.store(before.1, Relaxed);
        }
        s.tcp_reap();
        let seed = (nova_rt::ms() as u32).wrapping_mul(2654435761) ^ u32::from_be_bytes([s.mac.0[2], s.mac.0[3], s.mac.0[4], s.mac.0[5]]);
        if let Some(e) = s.renewal_tick(seed) { note(e); }
        IDLE_ROUNDS.fetch_add(1, Relaxed);
    })
}

unsafe extern "efiapi" fn udp(ip: u32, port: u16, data: *const u8, len: usize, out: *mut u8, max: usize, timeout_ms: u32) -> i32 {
    if data.is_null() || out.is_null() || len > 1472 { return NET_LINK; }
    // SAFETY: the caller's buffers of the stated lengths.
    let (data, out) = unsafe { (core::slice::from_raw_parts(data, len), core::slice::from_raw_parts_mut(out, max)) };
    configured(|s| {
        let reply = |r: &[u8], out: &mut [u8]| { let n = r.len().min(out.len()); out[..n].copy_from_slice(&r[..n]); n as i32 };
        let named = port == dns::PORT;
        if named {
            if let Some(r) = DNS.with(|c| c.get(addr(ip), data, nova_rt::ms())) { return reply(&r, out); }
        }
        let from = 49152 + (xid(s.mac) % 16000) as u16;
        match s.udp_exchange(addr(ip), port, from, data, timeout_ms as u64) {
            Ok(r) => { if named { DNS.with(|c| c.put(addr(ip), data, &r, nova_rt::ms())); } reply(&r, out) }
            Err(e) => code(e),
        }
    })
}

unsafe extern "efiapi" fn probe(ip: u32, ttl: u32, seq: u16, timeout_ms: u32, from: *mut u32, rtt_ms: *mut u32) -> i32 {
    configured(|s| match s.probe(addr(ip), ttl.min(255) as u8, 0x6e76, seq, timeout_ms as u64) {
        Ok((who, kind, ms)) => {
            // SAFETY: optional out pointers of the caller.
            unsafe { if !from.is_null() { *from = who.to_u32(); } if !rtt_ms.is_null() { *rtt_ms = ms as u32; } }
            match kind { Probe::Reply => PROBE_REPLY, Probe::TimeExceeded => PROBE_TIME_EXCEEDED, Probe::Unreachable => PROBE_UNREACHABLE }
        }
        Err(e) => code(e),
    })
}

unsafe extern "efiapi" fn arp(index: u32, ip: *mut [u8; 4], mac: *mut [u8; 6]) -> i32 {
    if ip.is_null() || mac.is_null() { return 0; }
    exclusive(0, |slot| match slot.as_ref().and_then(|s| s.arp_cache().get(index as usize)) {
        // SAFETY: checked for null above.
        Some(&(i, m)) => { unsafe { *ip = i.0; *mac = m.0; } 1 }
        None => 0,
    })
}

unsafe extern "efiapi" fn tcp_connect(ip: u32, port: u16, timeout_ms: u32) -> i32 {
    configured(|s| {
        s.tcp_reap();
        let isn = xid(s.mac);
        match s.tcp_connect(addr(ip), port, isn, timeout_ms as u64) {
            // what an earlier owner of the slot left unclaimed is not this program's
            Ok(h) => { if let Some((rx, tx)) = HELD.get(h) { rx.store(0, Relaxed); tx.store(0, Relaxed); } h as i32 }
            Err(e) => code(e),
        }
    })
}
unsafe extern "efiapi" fn tcp_send(handle: i32, data: *const u8, len: usize, timeout_ms: u32) -> i32 {
    if data.is_null() { return NET_LINK; }
    // SAFETY: the caller's buffer of `len` bytes.
    let data = unsafe { core::slice::from_raw_parts(data, len) };
    configured(|s| {
        claim(handle as usize);
        let (t0, r0) = (s.link.now_ms(), s.tcp_resends);
        let r = s.tcp_send(handle as usize, data, timeout_ms as u64);
        let (ms, resends) = (s.link.now_ms() - t0, s.tcp_resends - r0);
        if resends > 0 || ms > 500 { log(3, &format!("net: tcp_send {} of {} bytes in {} ms, sent again {} time(s)", r.unwrap_or(0), data.len(), ms, resends)); }
        match r { Ok(n) => n as i32, Err(e) => code(e) }
    })
}
unsafe extern "efiapi" fn tcp_recv(handle: i32, out: *mut u8, max: usize, timeout_ms: u32) -> i32 {
    if out.is_null() || max == 0 { return NET_LINK; }
    // SAFETY: the caller's buffer of `max` bytes.
    let out = unsafe { core::slice::from_raw_parts_mut(out, max) };
    configured(|s| { claim(handle as usize); match s.tcp_recv(handle as usize, out, timeout_ms as u64) { Ok(n) => n as i32, Err(e) => code(e) } })
}
unsafe extern "efiapi" fn tcp_close(handle: i32) {
    exclusive((), |slot| { if let Some(s) = slot.as_mut() { claim(handle as usize); s.tcp_close(handle as usize); } });
}
unsafe extern "efiapi" fn tcp_info(index: u32, out: *mut NetConn) -> i32 {
    if out.is_null() { return -1; }
    exclusive(-1, |slot| {
        let Some(s) = slot.as_ref() else { return -1 };
        let index = index as usize;
        if index >= s.conns.len() {
            // after the connections: the listeners
            let Some(l) = s.listeners.get(index - s.conns.len()) else { return -1 };
            let Some(l) = l else { return 0 };
            unsafe { *out = NetConn { peer: [0; 4], peer_port: 0, port: l.port, state: 6, queued: 0 }; }
            return 1;
        }
        let Some(c) = s.conns.get(index) else { return -1 };
        let Some(c) = c else { return 0 };
        let state = match c.state { State::SynSent => 1, State::Established if c.peer_closed => 3, State::Established => 2, State::Reset => 4, State::SynRcvd => 5 };
        // SAFETY: checked for null above.
        unsafe { *out = NetConn { peer: c.peer.0, peer_port: c.peer_port, port: c.port, state, queued: c.rx.len() as u32 }; }
        1
    })
}

unsafe extern "efiapi" fn tcp_listen(port: u16) -> i32 {
    configured(|s| match s.tcp_listen(port) { Ok(h) => h as i32, Err(e) => code(e) })
}
unsafe extern "efiapi" fn tcp_accept(listener: i32, timeout_ms: u32) -> i32 {
    configured(|s| match s.tcp_accept(listener as usize, timeout_ms as u64) { Ok(h) => { if let Some((rx, tx)) = HELD.get(h) { claim_into(rx, tx); } h as i32 } Err(e) => code(e) })
}
unsafe extern "efiapi" fn tcp_unlisten(listener: i32) {
    exclusive((), |slot| { if let Some(s) = slot.as_mut() { s.tcp_unlisten(listener as usize); } });
}

static SERVICE: NetService = NetService { version: NET_SERVICE_VERSION, size: core::mem::size_of::<NetService>() as u32, up, down, status, ping,
                                               udp, probe, arp, tcp_connect, tcp_send, tcp_recv, tcp_close, tcp_info, tcp_listen, tcp_accept, tcp_unlisten };

fn main(_args: &[String]) -> usize {
    if nova_rt::svc::service_lookup(NET_SERVICE).is_some() { println!("netd: already loaded"); return 1; }
    let r = nova_rt::svc::service_register(NET_SERVICE, NET_SERVICE_VERSION, &SERVICE as *const NetService as *const core::ffi::c_void);
    if r != 0 { println!("netd: this program needs a newer Nova kernel (services 9) (status {})", r); return 1; }
    if nova_rt::svc::idle_add(idle) != 0 { log(2, "net: no idle hook: ARP and pings are answered only during calls"); }
    log(3, "net: service loaded");
    0
}

nova_main!(main);
