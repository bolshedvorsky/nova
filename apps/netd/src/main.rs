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
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use nova_kbase::Global;
use nova_net::{Ip, Link, Mac, NetError, Stack};
use nova_rt::net::{net_devices, NetDevice};
use nova_rt::{nova_main, println};
use nova_sys::net::*;

/// Traffic not yet counted for a program (`flush`).
static RECEIVED: AtomicU64 = AtomicU64::new(0);
static SENT: AtomicU64 = AtomicU64::new(0);

/// Count the traffic for the program on whose behalf it moved. `acct` ends that program when Ctrl-C is pending, so it
/// is only called once nothing of the stack is borrowed or marked busy.
fn flush() {
    nova_rt::svc::acct(2, RECEIVED.swap(0, Relaxed));
    nova_rt::svc::acct(3, SENT.swap(0, Relaxed));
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
const NET_BUSY: i32 = -7;

fn log(level: usize, msg: &str) { nova_rt::log::write("app", level, msg); }

/// Run `f` on the stack unless another call is inside it.
fn exclusive<R>(busy: R, f: impl FnOnce(&mut Option<Stack<Snp>>) -> R) -> R {
    if BUSY.swap(true, Relaxed) { return busy; }
    let r = STACK.with(f);
    BUSY.store(false, Relaxed);
    flush();
    r
}

fn code(e: NetError) -> i32 {
    match e { NetError::Link => NET_LINK, NetError::Timeout => NET_TIMEOUT, NetError::Refused => NET_REFUSED, NetError::NotConfigured => NET_DOWN }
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
        let x = xid(s.mac);
        let r = if s.lease.is_some() { s.renew(x, timeout_ms as u64).or_else(|_| s.dhcp(x ^ 1, timeout_ms as u64)) } else { s.dhcp(x, timeout_ms as u64) };
        match r {
            Ok(l) => { log(3, &format!("net: address {}/{} router {} lease {} s", l.ip, l.mask.prefix_len(), l.router.unwrap_or(Ip::ZERO), l.lease_secs)); NET_OK }
            Err(e) => { log(1, &format!("net: dhcp: {:?}", e)); code(e) }
        }
    })
}

unsafe extern "efiapi" fn down() {
    exclusive((), |slot| { if slot.take().is_some() { log(3, "net: down, device given back"); } });   // dropping it gives the device back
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
    exclusive((), |slot| {
        let Some(s) = slot.as_mut() else { return };
        for _ in 0..32 { if s.poll().is_none() { break; } }
        IDLE_ROUNDS.fetch_add(1, Relaxed);
    })
}

static SERVICE: NetService = NetService { version: NET_SERVICE_VERSION, size: core::mem::size_of::<NetService>() as u32, up, down, status, ping };

fn main(_args: &[String]) -> usize {
    if nova_rt::svc::service_lookup(NET_SERVICE).is_some() { println!("netd: already loaded"); return 1; }
    let r = nova_rt::svc::service_register(NET_SERVICE, NET_SERVICE_VERSION, &SERVICE as *const NetService as *const core::ffi::c_void);
    if r != 0 { println!("netd: this program needs a newer Nova kernel (services 9) (status {})", r); return 1; }
    if nova_rt::svc::idle_add(idle) != 0 { log(2, "net: no idle hook: ARP and pings are answered only during calls"); }
    log(3, "net: service loaded");
    0
}

nova_main!(main);
