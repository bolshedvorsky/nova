//! The system trace: what the machine did lately, in a form that can still be read when it stops responding.
//!
//! Events go into a fixed ring (always on; recording allocates nothing and calls nothing, so it is safe in an interrupt).
//! A timer callback sends them out of the serial port as `NTR ...` lines: all the time after `trace on`, or the whole ring
//! once after `trace dump`. The callback also takes both words from the serial line (`NTR? dump`), so the Mac can ask a
//! machine whose console takes no keys any more (scripts/trace.py). Every dump and every second of streaming carries a
//! heartbeat: interrupts, console polls and keys so far, whether the console is waiting for a key, and where the
//! processor was last interrupted. Key events carry the characters typed: this is a debugging tool.
use core::cell::UnsafeCell;
use core::fmt::{self, Write};
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering::Relaxed};

pub const SLOTS: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind { None, Program, Image, Exit, Key, CtrlC, Desktop }

#[derive(Clone, Copy)]
pub struct Event { pub seq: u64, pub ms: u32, pub kind: Kind, pub a: u64, pub b: u64 }
const EMPTY: Event = Event { seq: u64::MAX, ms: 0, kind: Kind::None, a: 0, b: 0 };

pub struct Ring { slots: UnsafeCell<[Event; SLOTS]>, total: AtomicU64 }
// SAFETY: one CPU. A writer takes its slot number before filling it, so an interrupting writer uses another slot; a
// reader checks the sequence number of what it copied.
unsafe impl Sync for Ring {}

impl Ring {
    pub const fn new() -> Ring { Ring { slots: UnsafeCell::new([EMPTY; SLOTS]), total: AtomicU64::new(0) } }
    pub fn push(&self, ms: u32, kind: Kind, a: u64, b: u64) {
        let seq = self.total.fetch_add(1, Relaxed);
        // SAFETY: the index is below SLOTS.
        unsafe {
            let slot = (self.slots.get() as *mut Event).add((seq % SLOTS as u64) as usize);
            core::ptr::write_volatile(slot, Event { seq, ms, kind, a, b });
        }
    }
    pub fn total(&self) -> u64 { self.total.load(Relaxed) }
    pub fn oldest(&self) -> u64 { self.total().saturating_sub(SLOTS as u64) }
    pub fn get(&self, seq: u64) -> Option<Event> {
        // SAFETY: the index is below SLOTS.
        let e = unsafe { core::ptr::read_volatile((self.slots.get() as *const Event).add((seq % SLOTS as u64) as usize)) };
        (e.seq == seq).then_some(e)
    }
}
impl Default for Ring { fn default() -> Self { Ring::new() } }

/// The first 16 bytes of a program's command line, packed into an event's two words.
pub fn pack(name: &str) -> (u64, u64) {
    let mut b = [0u8; 16];
    for (d, s) in b.iter_mut().zip(name.bytes()) { *d = if (32..127).contains(&s) { s } else { b'?' }; }
    (u64::from_le_bytes(b[..8].try_into().unwrap()), u64::from_le_bytes(b[8..].try_into().unwrap()))
}

pub fn describe(e: &Event, out: &mut dyn Write) -> fmt::Result {
    write!(out, "{:5}.{:03} ", e.ms / 1000, e.ms % 1000)?;
    match e.kind {
        Kind::Program => {
            out.write_str("program ")?;
            for b in e.a.to_le_bytes().into_iter().chain(e.b.to_le_bytes()).take_while(|&b| b != 0) { out.write_char(b as char)?; }
            Ok(())
        }
        Kind::Image => write!(out, "image base=0x{:x} size=0x{:x}", e.a, e.b),
        Kind::Exit => write!(out, "exit status=0x{:x}", e.a),
        Kind::Key => {
            write!(out, "key scan=0x{:x} char=0x{:x}", e.a, e.b)?;
            if (33..127).contains(&e.b) { write!(out, " '{}'", e.b as u8 as char)?; }
            Ok(())
        }
        Kind::CtrlC => out.write_str("ctrl-c"),
        Kind::Desktop => out.write_str(if e.a != 0 { "desktop session starts" } else { "desktop session ends" }),
        Kind::None => out.write_str("?"),
    }
}

/// A line being built, on the stack; what does not fit is dropped.
pub struct Line { buf: [u8; 160], n: usize }
impl Line {
    pub fn new() -> Line { let mut l = Line { buf: [0; 160], n: 0 }; let _ = l.write_str("NTR "); l }
    /// The line with its end, ready to send.
    pub fn finish(&mut self) -> &[u8] { self.buf[self.n] = b'\n'; &self.buf[..=self.n] }
}
impl Default for Line { fn default() -> Self { Line::new() } }
impl Write for Line {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes() { if self.n < self.buf.len() - 1 { self.buf[self.n] = b; self.n += 1; } }
        Ok(())
    }
}

/// A request that came over the serial line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Request { On, Off, Dump, Quiet }
/// How long `NTR? quiet` keeps the line silent: the other end is about to disconnect (some hosts refuse every later
/// connection if bytes are written while their client goes away).
const QUIET_MS: u32 = 3000;
pub fn request(line: &[u8]) -> Option<Request> {
    // anything may precede it (the clipboard daemon's pings, noise)
    let at = line.windows(5).position(|w| w == b"NTR? ")?;
    match &line[at + 5..] { b"on" => Some(Request::On), b"off" => Some(Request::Off), b"dump" => Some(Request::Dump), b"quiet" => Some(Request::Quiet), _ => None }
}

/// Collects the bytes of the serial line and finds the requests in it.
pub struct Listener { buf: [u8; 64], n: usize }
impl Listener {
    pub const fn new() -> Listener { Listener { buf: [0; 64], n: 0 } }
    pub fn byte(&mut self, b: u8) -> Option<Request> {
        if b == b'\n' || b == b'\r' {
            let r = request(&self.buf[..self.n]);
            self.n = 0;
            return r;
        }
        // keep the end of a long line: a request comes last
        if self.n == self.buf.len() { self.buf.copy_within(32.., 0); self.n -= 32; }
        self.buf[self.n] = b;
        self.n += 1;
        None
    }
}
impl Default for Listener { fn default() -> Self { Listener::new() } }
static LISTENER: crate::global::Global<Listener> = crate::global::Global::new(Listener::new());
/// Bytes that came over the serial line (read by the timer here, or by the desktop's clipboard bridge).
pub fn heard(bytes: &[u8]) {
    for &b in bytes { if let Some(r) = LISTENER.with(|l| l.byte(b)) { apply(r); } }
}

static RING: Ring = Ring::new();
static QUIET: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
static STREAM: AtomicBool = AtomicBool::new(false);
static DUMP: AtomicU8 = AtomicU8::new(0);
static IRQS: AtomicU64 = AtomicU64::new(0);
static POLLS: AtomicU64 = AtomicU64::new(0);
static KEYS: AtomicU64 = AtomicU64::new(0);
static WAITING: AtomicBool = AtomicBool::new(false);
static LAST_PC: AtomicU64 = AtomicU64::new(0);

fn now() -> u32 { crate::platform::ms64() as u32 }
pub fn event(kind: Kind, a: u64, b: u64) { RING.push(now(), kind, a, b); }
pub fn key(scan: u16, ch: u16) {
    #[cfg(target_os = "uefi")]
    crate::entropy::stir();
    KEYS.fetch_add(1, Relaxed); event(Kind::Key, scan as u64, ch as u64);
}
pub fn polled() { POLLS.fetch_add(1, Relaxed); }
pub fn waiting(on: bool) { WAITING.store(on, Relaxed); }
/// From the interrupt stub: where the processor was.
pub fn interrupted_at(pc: u64) { IRQS.fetch_add(1, Relaxed); LAST_PC.store(pc, Relaxed); }
pub fn streaming() -> bool { STREAM.load(Relaxed) }
pub fn apply(r: Request) {
    match r { Request::On => STREAM.store(true, Relaxed), Request::Off => STREAM.store(false, Relaxed), Request::Dump => DUMP.store(1, Relaxed), Request::Quiet => QUIET.store(now().wrapping_add(QUIET_MS), Relaxed) }
}
/// `trace=serial` in nova.ini: stream from boot on.
pub fn configure(ini: &str) { if ini.lines().any(|l| l.trim() == "trace=serial") { apply(Request::On); } }

fn c_trace(cx: &mut crate::cmd::Cx, args: &str) {
    use crate::out;
    match args.trim() {
        "on" => { apply(Request::On); out!(cx.io, "trace: streaming to the serial port\n"); }
        "off" => { apply(Request::Off); out!(cx.io, "trace: off (still recorded)\n"); }
        "dump" => { apply(Request::Dump); out!(cx.io, "trace: the last events go out of the serial port\n"); }
        "show" => {
            for seq in RING.total().saturating_sub(30)..RING.total() {
                let Some(e) = RING.get(seq) else { continue };
                let mut s = alloc::string::String::new();
                let _ = describe(&e, &mut s);
                out!(cx.io, "{}\n", s);
            }
        }
        "" => out!(cx.io, "trace: {}; {} events, {} keys, {} console polls, {} interrupts\n", if streaming() { "streaming" } else { "recording" },
                   RING.total(), KEYS.load(Relaxed), POLLS.load(Relaxed), IRQS.load(Relaxed)),
        _ => out!(cx.io, "usage: trace [on|off|dump|show]\n"),
    }
}
pub fn register_command() {
    crate::cmd::register_all("trace", &[
        crate::cmd::Command { name: "trace", group: Some("System"), usage: "trace [on|off|dump|show]", help: "system trace: recent events, streamed to the serial port", run: c_trace },
    ]);
}

#[cfg(target_os = "uefi")]
pub use imp::start;

#[cfg(target_os = "uefi")]
mod imp {
    use super::*;
    use crate::global::Global;
    use crate::klog::{self, Entry, Fac};
    use crate::{klog_info, klog_warn};
    use core::ffi::c_void;
    use core::ptr::null_mut;
    use nova_rt::devices::SerialPort;

    struct Out { port: Option<SerialPort>, next: u64, log: u64, beat: u32, streaming: bool, dumping: Option<u64> }
    /// Used by the timer callback only (set up before the timer starts).
    static OUT: Global<Out> = Global::new(Out { port: None, next: 0, log: 0, beat: 0, streaming: false, dumping: None });
    static KERNEL: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
    /// Most lines sent in one tick, so that the callback stays short.
    const PER_TICK: usize = 20;

    fn send(port: &SerialPort, line: &mut Line) -> bool {
        let mut rest = line.finish();
        let mut tries = 0;
        while !rest.is_empty() && tries < 4 {
            match port.write(rest) { Ok(n) if n > 0 => rest = &rest[n.min(rest.len())..], _ => tries += 1 }
        }
        rest.is_empty()
    }

    fn heartbeat(port: &SerialPort) {
        let mut l = Line::new();
        let (t, pc, base, size) = (now(), LAST_PC.load(Relaxed), KERNEL[0].load(Relaxed), KERNEL[1].load(Relaxed));
        let _ = write!(l, "{:5}.{:03} heartbeat irq={} polls={} keys={} waiting={} pc=", t / 1000, t % 1000,
                       IRQS.load(Relaxed), POLLS.load(Relaxed), KEYS.load(Relaxed), WAITING.load(Relaxed) as u8);
        let _ = if pc.wrapping_sub(base) < size { write!(l, "kernel+0x{:x}", pc - base) } else { write!(l, "0x{:x}", pc) };
        send(port, &mut l);
    }

    fn tick(o: &mut Out) {
        let Some(port) = o.port.as_ref() else { return };
        // requests from the line; in the desktop its clipboard bridge reads it and passes the bytes on (`heard`)
        if !crate::gui::host::serial_attached() {
            let mut b = [0u8; 1];
            for _ in 0..64 {
                if !port.readable() || port.read(&mut b).unwrap_or(0) != 1 { break; }
                heard(&b);
            }
        }
        if now() < QUIET.load(Relaxed) { return; }
        if DUMP.swap(0, Relaxed) != 0 {
            o.dumping = Some(RING.total());
            o.next = RING.oldest();
            o.log = klog::global().total().saturating_sub(20);
            let mut l = Line::new();
            let _ = write!(l, "dump kernel base=0x{:x} size=0x{:x}", KERNEL[0].load(Relaxed), KERNEL[1].load(Relaxed));
            send(port, &mut l);
            heartbeat(port);
        }
        let on = streaming();
        if on && !o.streaming && o.dumping.is_none() { o.next = RING.total(); o.log = klog::global().total(); }
        o.streaming = on;
        if !on && o.dumping.is_none() { return; }
        for _ in 0..PER_TICK {
            if o.next >= RING.total() { break; }
            if o.next < RING.oldest() { o.next = RING.oldest(); }
            if let Some(e) = RING.get(o.next) {
                let mut l = Line::new();
                let _ = describe(&e, &mut l);
                if !send(port, &mut l) { return; }                  // nobody reads: try again later
            }
            o.next += 1;
        }
        for _ in 0..PER_TICK {
            let mut e = [Entry::EMPTY; 1];
            let (got, next) = klog::global().read(o.log, &mut e);
            if got == 0 { o.log = next; break; }
            let mut l = Line::new();
            let _ = l.write_str("log ");
            let _ = klog::format_line(&e[0], &mut l);
            if !send(port, &mut l) { return; }
            o.log = next;
        }
        if let Some(end) = o.dumping {
            if o.next >= end && o.log >= klog::global().total() {
                let mut l = Line::new();
                let _ = l.write_str("end");
                send(port, &mut l);
                o.dumping = None;
            }
        }
        o.beat += 1;
        if on && o.beat >= 10 { o.beat = 0; heartbeat(port); }
    }

    unsafe extern "efiapi" fn on_timer(_: *mut c_void, _: *mut c_void) { OUT.with(tick); }

    /// Start the timer that sends the trace (boot step). `base`/`size`: the kernel's image, for resolving addresses.
    pub fn start(base: u64, size: u64) {
        KERNEL[0].store(base, Relaxed);
        KERNEL[1].store(size, Relaxed);
        let Some(port) = nova_rt::devices::serial_ports().into_iter().next() else { return };
        OUT.with(|o| o.port = Some(port));
        type Create = unsafe extern "efiapi" fn(u32, usize, unsafe extern "efiapi" fn(*mut c_void, *mut c_void), *mut c_void, *mut *mut c_void) -> usize;
        type SetTimer = unsafe extern "efiapi" fn(*mut c_void, u32, u64) -> usize;
        let bs = nova_rt::boot_services();
        let mut event: *mut c_void = null_mut();
        // SAFETY: CreateEvent(EVT_TIMER | EVT_NOTIFY_SIGNAL, TPL_CALLBACK) and a periodic SetTimer of 100 ms.
        let ok = unsafe {
            let create: Create = core::mem::transmute(bs.create_event);
            let set: SetTimer = core::mem::transmute(bs.set_timer);
            create(0x8000_0200, 8, on_timer, null_mut(), &mut event) == 0 && set(event, 1, 1_000_000) == 0
        };
        if ok { klog_info!(Fac::Kernel, "system trace on the serial port (kernel at 0x{:x})", base); }
        else { klog_warn!(Fac::Kernel, "system trace: no timer"); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::boxed::Box;
    use alloc::string::String;
    fn text(e: Event) -> String { let mut s = String::new(); describe(&e, &mut s).unwrap(); s }

    #[test]
    fn the_ring_keeps_the_newest() {
        let r = Box::new(Ring::new());
        for i in 0..SLOTS as u64 + 5 { r.push(i as u32, Kind::Key, 0, i); }
        assert_eq!(r.oldest(), 5);
        assert!(r.get(4).is_none());
        assert_eq!(r.get(SLOTS as u64 + 4).unwrap().b, SLOTS as u64 + 4);
    }
    #[test]
    fn events_read_as_text() {
        let (a, b) = pack("ls.efi -l /usr/share/games");
        assert_eq!(text(Event { seq: 0, ms: 61_005, kind: Kind::Program, a, b }), "   61.005 program ls.efi -l /usr/s");
        assert_eq!(text(Event { seq: 0, ms: 1, kind: Kind::Key, a: 0, b: b'q' as u64 }), "    0.001 key scan=0x0 char=0x71 'q'");
        let mut l = Line::new();
        l.write_str(&"x".repeat(500)).unwrap();
        let sent = l.finish();
        assert!(sent.len() == 160 && sent.starts_with(b"NTR x") && sent.ends_with(b"\n"));
    }
    #[test]
    fn requests_from_the_line() {
        assert_eq!(request(b"NCB1 PNTR? dump"), Some(Request::Dump));
        assert_eq!(request(b"NTR? on"), Some(Request::On));
        assert_eq!(request(b"NTR? reboot"), None);
        assert_eq!(request(b"NTR dump"), None);
        let mut l = Listener::new();
        let got: alloc::vec::Vec<_> = [&[b'x'; 200][..], b"NTR? off\nNCB1 P\nNTR? on\n"].concat().into_iter().filter_map(|b| l.byte(b)).collect();
        assert_eq!(got, [Request::Off, Request::On]);
    }
}
