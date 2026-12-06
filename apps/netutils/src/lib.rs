//! What the network tools share: reaching the resident service, names, and connections.
#![no_std]
extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use nova_net::{dns, Ip};
use nova_rt::println;
use nova_sys::net::*;

pub fn err_text(e: i32) -> &'static str {
    match e {
        NET_NO_DEVICE => "no network device", NET_DEVICE => "the device did not start", NET_TIMEOUT => "no answer",
        NET_REFUSED => "refused by the DHCP server", NET_DOWN => "the network is down", NET_LINK => "the device refused to send",
        NET_BUSY => "the network service is busy", NET_RESET => "connection refused or reset", NET_NO_SOCKET => "too many connections",
        NET_IN_USE => "the port is already in use",
        _ => "failed",
    }
}

/// The resident service, if it is loaded and new enough for these tools.
pub fn loaded() -> Option<&'static NetService> {
    nova_rt::svc::service_lookup(NET_SERVICE).filter(|s| s.1 >= 2)
        // SAFETY: the table is a static of the resident netd image, registered under this name by netd only.
        .map(|s| unsafe { &*(s.0 as *const NetService) })
}

pub fn status(s: &NetService) -> NetStatus {
    let mut st = NetStatus::default();
    unsafe { (s.status)(&mut st) };
    st
}

/// The service with an address, loading `/bin/netd` and asking for one as needed. Complains and gives None otherwise.
pub fn online(tool: &str) -> Option<&'static NetService> {
    if loaded().is_none() {
        let _ = nova_rt::svc::spawn("/bin/netd.efi", "netd", None, None, false);
    }
    let Some(s) = loaded() else { println!("{}: cannot load the network service", tool); return None };
    if status(s).up == 0 {
        let r = unsafe { (s.up)(10_000) };
        if r != NET_OK { println!("{}: {}", tool, err_text(r)); return None; }
    }
    Some(s)
}

/// The address of `name`: a dotted quad, or what the DNS server says.
pub fn resolve(s: &NetService, name: &str) -> Result<Vec<Ip>, String> {
    if let Some(ip) = Ip::parse(name) { return Ok(alloc::vec![ip]); }
    let server = status(s).dns;
    if server == [0; 4] { return Err(String::from("no name server")); }
    let id = nova_rt::ms() as u16 ^ 0x5a5a;
    let Some(q) = dns::query(id, name) else { return Err(String::from("not a host name")) };
    let mut reply = [0u8; 1500];
    let n = unsafe { (s.udp)(u32::from_be_bytes(server), dns::PORT, q.as_ptr(), q.len(), reply.as_mut_ptr(), reply.len(), 5000) };
    nova_rt::svc::checkpoint();
    if n < 0 { return Err(String::from(err_text(n))); }
    match dns::answer(id, &reply[..n as usize]) {
        Ok(a) if !a.is_empty() => Ok(a),
        Ok(_) | Err(dns::Error::NoSuchName) => Err(String::from("unknown host")),
        Err(_) => Err(String::from("the name server's answer made no sense")),
    }
}

/// `online` and one address for `host`.
pub fn target(tool: &str, host: &str) -> Option<(&'static NetService, Ip)> {
    let s = online(tool)?;
    match resolve(s, host) { Ok(a) => Some((s, a[0])), Err(e) => { println!("{}: {}: {}", tool, host, e); None } }
}

/// The wall clock as seconds since 1970 (UTC), from the firmware's real-time clock.
pub fn unix_now() -> Option<i64> {
    let rt = nova_rt::system_table().runtime_services as *const nova_sys::gui::RuntimeServicesHead;
    if rt.is_null() { return None; }
    let mut t = nova_sys::EfiTime { year: 0, month: 0, day: 0, hour: 0, minute: 0, second: 0, pad1: 0, nanosecond: 0, timezone: 0, daylight: 0, pad2: 0 };
    // SAFETY: the firmware's GetTime, with a struct of the right layout.
    if unsafe { ((*rt).get_time)(&mut t, core::ptr::null_mut()) } != nova_sys::SUCCESS { return None; }
    if t.year < 2020 { return None; }                       // an unset clock
    Some(nova_net::x509::unix_time(t.year as i64, t.month as i64, t.day as i64, t.hour as i64, t.minute as i64, t.second as i64))
}

/// Wait `ms` in short steps, so that Ctrl-C and the other tasks get their turn.
pub fn pause(ms: u64) {
    let end = nova_rt::ms() + ms;
    while nova_rt::ms() < end { nova_rt::svc::checkpoint(); nova_rt::sleep_ms(10); }
}

/// A TCP connection, closed when dropped. (Ctrl-C ends a program without dropping: netd drops a connection nobody has
/// called about for 30 s.)
pub struct Tcp { s: &'static NetService, h: i32 }

impl Tcp {
    pub fn connect(s: &'static NetService, ip: Ip, port: u16) -> Result<Tcp, i32> {
        let h = unsafe { (s.tcp_connect)(ip.to_u32(), port, 8000) };
        if h < 0 { Err(h) } else { Ok(Tcp { s, h }) }
    }
    pub fn send_all(&self, mut data: &[u8]) -> Result<(), i32> {
        while !data.is_empty() {
            let n = unsafe { (self.s.tcp_send)(self.h, data.as_ptr(), data.len(), 10_000) };
            nova_rt::svc::checkpoint();
            if n <= 0 { return Err(if n == 0 { NET_TIMEOUT } else { n }); }
            data = &data[n as usize..];
        }
        Ok(())
    }
    /// Bytes into `buf` (0: the other side has finished), giving up after `idle_ms` without any.
    pub fn recv(&self, buf: &mut [u8], idle_ms: u64) -> Result<usize, i32> {
        let end = nova_rt::ms() + idle_ms;
        loop {
            // short waits inside the service: Ctrl-C only acts between calls
            let n = unsafe { (self.s.tcp_recv)(self.h, buf.as_mut_ptr(), buf.len(), 100) };
            nova_rt::svc::checkpoint();
            if n >= 0 { return Ok(n as usize); }
            if n != NET_TIMEOUT || nova_rt::ms() >= end { return Err(n); }
        }
    }
}
impl Drop for Tcp {
    fn drop(&mut self) { unsafe { (self.s.tcp_close)(self.h) } }
}

/// A port being listened on, given up when dropped.
pub struct Listener { s: &'static NetService, h: i32, pub port: u16 }

impl Listener {
    /// Listen on `port` (needs net service version 3).
    pub fn bind(s: &'static NetService, port: u16) -> Result<Listener, i32> {
        if nova_rt::svc::service_lookup(NET_SERVICE).is_none_or(|v| v.1 < 3) { return Err(NET_DOWN); }
        let h = unsafe { (s.tcp_listen)(port) };
        if h < 0 { Err(h) } else { Ok(Listener { s, h, port }) }
    }
    /// The next connection, waiting up to `wait_ms` (Ctrl-C acts between short waits); None when nobody came.
    pub fn accept(&self, wait_ms: u64) -> Option<Tcp> {
        let end = nova_rt::ms() + wait_ms;
        loop {
            let h = unsafe { (self.s.tcp_accept)(self.h, 100) };
            nova_rt::svc::checkpoint();
            if h >= 0 { return Some(Tcp { s: self.s, h }); }
            if h != NET_TIMEOUT || nova_rt::ms() >= end { return None; }
        }
    }
}
impl Drop for Listener {
    fn drop(&mut self) { unsafe { (self.s.tcp_unlisten)(self.h) } }
}

/// `tool!(main_function);` is the whole frame of a program.
#[macro_export]
macro_rules! tool {
    ($main:ident) => { nova_rt::nova_main!($main); };
}
