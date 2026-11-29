//! klog: the kernel log core (port of src/kernel/klog.c). Producers write structured entries {time, facility, level,
//! text} into one fixed RAM ring; consumers (the `log` command in `logcmd`, the `/nova.log` sink in `logfile`, programs
//! through the services protocol) read them with cursors (sequence numbers).
//!
//! Nothing here allocates or calls the firmware, so logging works from the earliest boot code and from a firmware
//! callback at a raised TPL. A `busy` flag serialises a writer and a callback that interrupts it: the interrupting
//! writer drops its entry and counts it (never spins). Readers copy an entry and re-check its sequence number.
//!
//! Use: `klog_info!(Fac::Disk, "loaded {} files", n)` (also `klog_crit/err/warn/debug/verb!`). A filtered level costs one
//! table lookup and the arguments are not evaluated. New facility = one line in the `facilities!` table below.
use core::cell::{Cell, UnsafeCell};
use core::fmt::{self, Write};
use core::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, AtomicU8, Ordering::*};

use alloc::string::String;

/// The facility table: `Name "text"`. Each one is a separate log with its own threshold and `log.<name>` ini key.
macro_rules! facilities {
    ($($id:ident $name:literal),* $(,)?) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        #[repr(u8)]
        pub enum Fac { $($id),* }
        /// Facility names, indexed by `Fac as usize` (the `facility` field of an entry).
        pub const FAC_NAMES: &[&str] = &[$($name),*];
        /// The same names with a trailing NUL (for the services protocol's `log_facility`).
        pub const FAC_CSTRS: &[&[u8]] = &[$(concat!($name, "\0").as_bytes()),*];
    };
}
facilities! {
    Kernel "kernel",     // boot, memory
    Disk "disk",         // FAT load / rescan / write
    Fs "fs",             // the RAM file store
    Exec "exec",         // program start/exit, spawn, run_command
    Shell "shell",       // the command interpreter
    Display "display",   // graphics modes, GOP
    Input "input",       // keyboard, USB tablet, pointer
    Gui "gui",           // the window service and its clients
    Posix "posix",       // services protocol / libc layer
    App "app",           // messages from programs (syslog, nova_log)
}
pub const FAC_COUNT: usize = FAC_NAMES.len();

impl Fac {
    pub fn from_index(i: usize) -> Option<Fac> {
        if i < FAC_COUNT { Some(unsafe { core::mem::transmute::<u8, Fac>(i as u8) }) } else { None }  // SAFETY: repr(u8), dense, checked
    }
    pub fn name(self) -> &'static str { FAC_NAMES[self as usize] }
    /// Case-insensitive lookup by name.
    pub fn from_name(name: &str) -> Option<Fac> {
        FAC_NAMES.iter().position(|n| n.eq_ignore_ascii_case(name)).and_then(Fac::from_index)
    }
}

/// Severity, most severe first. An entry is kept when its level is at or below the facility's threshold.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[repr(u8)]
pub enum Level { Critical = 0, Error, Warning, Info, Debug, Verbose }
pub const LEVEL_COUNT: usize = 6;
const LEVEL_NAMES: [&str; LEVEL_COUNT] = ["critical", "error", "warning", "info", "debug", "verbose"];
const LEVEL_LETTERS: [char; LEVEL_COUNT] = ['C', 'E', 'W', 'I', 'D', 'V'];

impl Level {
    pub fn from_u8(v: u8) -> Option<Level> {
        if (v as usize) < LEVEL_COUNT { Some(unsafe { core::mem::transmute::<u8, Level>(v) }) } else { None }  // SAFETY: repr(u8), dense, checked
    }
    pub fn name(self) -> &'static str { LEVEL_NAMES[self as usize] }
    pub fn letter(self) -> char { LEVEL_LETTERS[self as usize] }
    /// A level name, an unambiguous prefix ("warn", "err") or a digit 0..5.
    pub fn parse(s: &str) -> Option<Level> {
        let b = s.as_bytes();
        if b.is_empty() { return None; }
        if b.len() == 1 && (b'0'..=b'5').contains(&b[0]) { return Level::from_u8(b[0] - b'0'); }
        if let Some(i) = LEVEL_NAMES.iter().position(|n| n.eq_ignore_ascii_case(s)) { return Level::from_u8(i as u8); }
        let mut hit = None;
        for (i, n) in LEVEL_NAMES.iter().enumerate() {
            if n.len() >= s.len() && n.as_bytes()[..s.len()].eq_ignore_ascii_case(b) {
                if hit.is_some() { return None; }
                hit = Some(i as u8);
            }
        }
        hit.and_then(Level::from_u8)
    }
}

/// What a threshold applies to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target { Default, File, Fac(Fac) }

pub const TEXT: usize = 112;
pub const SLOTS: usize = 1024;
const INHERIT: u8 = 0xFF;

/// One log record, exactly 128 bytes; the same layout as `NovaLogEntry` in nova/services.h.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Entry { pub seq: u64, pub ms: u32, pub fac: u8, pub lvl: u8, pub len: u16, pub text: [u8; TEXT] }
impl Entry {
    pub const EMPTY: Entry = Entry { seq: u64::MAX, ms: 0, fac: 0, lvl: 0, len: 0, text: [0; TEXT] };
    pub fn text(&self) -> &str { core::str::from_utf8(&self.text[..(self.len as usize).min(TEXT)]).unwrap_or("") }
}

/// A fixed buffer that cuts what does not fit (formatting target on the logging path: no allocation).
struct Trunc { buf: [u8; TEXT], n: usize }
impl Write for Trunc {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for &b in s.as_bytes() { if self.n < TEXT - 1 { self.buf[self.n] = b; self.n += 1; } }
        Ok(())
    }
}

pub struct Klog {
    eff: [AtomicU8; FAC_COUNT],
    over: [AtomicU8; FAC_COUNT],
    deflevel: AtomicU8,
    filelevel: AtomicU8,
    ring: UnsafeCell<[Entry; SLOTS]>,
    total: AtomicU64,
    floor: AtomicU64,
    busy_drops: AtomicU64,
    busy: AtomicBool,
    atomic: AtomicI32,
    clock: Cell<Option<fn() -> u64>>,
    origin: Cell<u64>,
    sink: Cell<Option<fn(&Klog)>>,
    in_flush: Cell<bool>,
}

// SAFETY: one CPU. The only concurrent writer is a firmware callback, serialised by `busy`; the `Cell`s are only
// changed from the main flow (init, set_clock, set_sink, flush) and read by the callback as plain words.
unsafe impl Sync for Klog {}

#[allow(clippy::declare_interior_mutable_const)]
const A8: AtomicU8 = AtomicU8::new(INHERIT);
#[allow(clippy::declare_interior_mutable_const)]
const AI: AtomicU8 = AtomicU8::new(Level::Info as u8);

impl Klog {
    pub const fn new() -> Klog {
        Klog {
            eff: [AI; FAC_COUNT_ARR], over: [A8; FAC_COUNT_ARR],
            deflevel: AtomicU8::new(Level::Info as u8), filelevel: AtomicU8::new(Level::Info as u8),
            ring: UnsafeCell::new([Entry::EMPTY; SLOTS]),
            total: AtomicU64::new(0), floor: AtomicU64::new(0), busy_drops: AtomicU64::new(0),
            busy: AtomicBool::new(false), atomic: AtomicI32::new(0),
            clock: Cell::new(None), origin: Cell::new(0), sink: Cell::new(None), in_flush: Cell::new(false),
        }
    }

    /// Start: time zero is now, thresholds back to the defaults, ring empty, no sink.
    pub fn init(&self, clock: Option<fn() -> u64>) {
        for i in 0..FAC_COUNT { self.over[i].store(INHERIT, Relaxed); }
        self.deflevel.store(Level::Info as u8, Relaxed);
        self.filelevel.store(Level::Info as u8, Relaxed);
        self.recompute();
        self.total.store(0, Relaxed); self.floor.store(0, Relaxed); self.busy_drops.store(0, Relaxed);
        self.busy.store(false, Relaxed); self.in_flush.set(false); self.sink.set(None); self.atomic.store(0, Relaxed);
        for i in 0..SLOTS { self.slot_write(i, |e| e.seq = u64::MAX); }
        self.set_clock(clock);
    }
    pub fn set_clock(&self, clock: Option<fn() -> u64>) {
        self.clock.set(clock);
        self.origin.set(clock.map_or(0, |f| f()));
    }
    pub fn set_sink(&self, sink: Option<fn(&Klog)>) { self.sink.set(sink); }

    fn slot_write(&self, i: usize, f: impl FnOnce(&mut Entry)) {
        // SAFETY: i < SLOTS; the writer holds `busy` (or init runs single threaded); readers copy and re-check `seq`.
        unsafe { f(&mut *(self.ring.get() as *mut Entry).add(i)) }
    }
    fn slot_read(&self, i: usize) -> Entry {
        // SAFETY: i < SLOTS; a torn copy is detected by the caller through the sequence number.
        unsafe { core::ptr::read_volatile((self.ring.get() as *const Entry).add(i)) }
    }

    // ---- thresholds
    fn recompute(&self) {
        for i in 0..FAC_COUNT {
            let o = self.over[i].load(Relaxed);
            self.eff[i].store(if o == INHERIT { self.deflevel.load(Relaxed) } else { o }, Relaxed);
        }
    }
    /// Is a message of this level wanted? One table lookup; safe from a callback.
    #[inline]
    pub fn on(&self, fac: Fac, lvl: Level) -> bool { (lvl as u8) <= self.eff[fac as usize].load(Relaxed) }
    /// The effective level of a target.
    pub fn level(&self, t: Target) -> Level {
        let v = match t { Target::Default => self.deflevel.load(Relaxed), Target::File => self.filelevel.load(Relaxed), Target::Fac(f) => self.eff[f as usize].load(Relaxed) };
        Level::from_u8(v).unwrap_or(Level::Info)
    }
    /// The facility's own setting, `None` when it inherits the default.
    pub fn override_of(&self, f: Fac) -> Option<Level> { Level::from_u8(self.over[f as usize].load(Relaxed)) }
    /// Set a threshold; `None` clears a facility's override (not allowed for Default/File: returns false).
    pub fn set_level(&self, t: Target, lvl: Option<Level>) -> bool {
        match (t, lvl) {
            (Target::File, Some(l)) => self.filelevel.store(l as u8, Relaxed),
            (Target::Default, Some(l)) => { self.deflevel.store(l as u8, Relaxed); self.recompute(); }
            (Target::Fac(f), l) => { self.over[f as usize].store(l.map_or(INHERIT, |l| l as u8), Relaxed); self.recompute(); }
            _ => return false,
        }
        true
    }
    /// default := lvl and every override cleared.
    pub fn set_all(&self, lvl: Level) {
        self.deflevel.store(lvl as u8, Relaxed);
        for i in 0..FAC_COUNT { self.over[i].store(INHERIT, Relaxed); }
        self.recompute();
    }

    // ---- writing
    /// Mark the code as running in a firmware callback: an error entry must not try to flush to disk.
    pub fn enter_callback(&self) { self.atomic.fetch_add(1, Relaxed); }
    pub fn leave_callback(&self) { self.atomic.fetch_sub(1, Relaxed); }
    pub fn in_callback(&self) -> bool { self.atomic.load(Relaxed) > 0 }

    /// Add a message that is already formatted (control and non-ASCII bytes become blanks / '?').
    pub fn write(&self, fac: Fac, lvl: Level, msg: &str) {
        let now = self.clock.get().map_or(0, |f| f().wrapping_sub(self.origin.get()));
        if self.busy.swap(true, Acquire) { self.busy_drops.fetch_add(1, Relaxed); return; }
        let seq = self.total.load(Relaxed);
        let i = (seq % SLOTS as u64) as usize;
        self.slot_write(i, |e| {
            e.seq = u64::MAX;                                  // readers skip a slot that is being rewritten
            e.ms = now as u32; e.fac = fac as u8; e.lvl = lvl as u8;
            let mut n = 0;
            for &b in msg.as_bytes().iter().take(TEXT - 1) {
                e.text[n] = if (32..127).contains(&b) { b } else if b < 32 || b == 127 { b' ' } else { b'?' };
                n += 1;
            }
            e.text[n] = 0; e.len = n as u16;
        });
        core::sync::atomic::fence(Release);
        self.slot_write(i, |e| e.seq = seq);
        self.total.store(seq + 1, Release);
        self.busy.store(false, Release);
        if lvl <= Level::Error && !self.in_callback() && !self.in_flush.get() && self.sink.get().is_some() { self.flush(); }
    }
    /// Format and add (the macros call this after `on`). No allocation: a 112 byte stack buffer.
    pub fn emit(&self, fac: Fac, lvl: Level, args: fmt::Arguments) {
        let mut t = Trunc { buf: [0; TEXT], n: 0 };
        let _ = t.write_fmt(args);
        // SAFETY: only bytes copied from valid str pieces; `write` re-sanitises to ASCII anyway.
        self.write(fac, lvl, unsafe { core::str::from_utf8_unchecked(&t.buf[..t.n]) });
    }

    // ---- reading
    pub fn total(&self) -> u64 { self.total.load(Acquire) }
    pub fn oldest(&self) -> u64 {
        let t = self.total();
        let o = if t > SLOTS as u64 { t - SLOTS as u64 } else { 0 };
        o.max(self.floor.load(Relaxed))
    }
    /// Entries lost: overwritten, or refused because a callback interrupted a writer.
    pub fn dropped(&self) -> u64 {
        let t = self.total();
        (if t > SLOTS as u64 { t - SLOTS as u64 } else { 0 }) + self.busy_drops.load(Relaxed)
    }
    /// `log -c`: forget everything written so far (sequence numbers go on).
    pub fn clear(&self) { self.floor.store(self.total(), Relaxed); }
    /// Copy up to `out.len()` entries with seq >= cursor; returns (count, the cursor to continue with).
    pub fn read(&self, cursor: u64, out: &mut [Entry]) -> (usize, u64) {
        let (end, old) = (self.total(), self.oldest());
        let mut seq = cursor.max(old);
        let mut n = 0;
        while seq < end && n < out.len() {
            let i = (seq % SLOTS as u64) as usize;
            if self.slot_read(i).seq == seq {
                let e = self.slot_read(i);
                if e.seq == seq { out[n] = e; n += 1; }
            }
            seq += 1;
        }
        (n, seq)
    }

    // ---- sink
    /// Run the registered sink (the /nova.log writer) at a safe point; never call from a callback.
    pub fn flush(&self) {
        if self.in_flush.get() { return; }
        if let Some(s) = self.sink.get() { self.in_flush.set(true); s(self); self.in_flush.set(false); }
    }

    // ---- nova.ini keys: loglevel=, logfile=, log.<facility>=
    /// Apply the log keys of an ini text; returns the number of recognised settings.
    pub fn config_apply(&self, text: &str) -> usize {
        let mut found = 0;
        for line in text.split(['\n', '\r']) {
            if let Some((t, val)) = parse_key(line) {
                if let Some(l) = Level::parse(val) { if self.set_level(t, Some(l)) { found += 1; } }
            }
        }
        found
    }
    /// The old ini text minus its log keys, plus the current settings (non-default ones), at most `max` bytes.
    pub fn config_rewrite(&self, old: &str, max: usize) -> String {
        let mut out = String::new();
        for line in old.split(['\n', '\r']) {
            if !line.is_empty() && parse_key(line).is_none() && out.len() + line.len() + 1 < max { out.push_str(line); out.push('\n'); }
        }
        let mut add = |s: String| if out.len() + s.len() < max { out.push_str(&s); };
        if self.level(Target::Default) != Level::Info { add(alloc::format!("loglevel={}\n", self.level(Target::Default).name())); }
        if self.level(Target::File) != Level::Info { add(alloc::format!("logfile={}\n", self.level(Target::File).name())); }
        for i in 0..FAC_COUNT {
            let f = Fac::from_index(i).unwrap();
            if let Some(l) = self.override_of(f) { add(alloc::format!("log.{}={}\n", f.name(), l.name())); }
        }
        out
    }
}

const FAC_COUNT_ARR: usize = FAC_COUNT;

impl Default for Klog { fn default() -> Self { Klog::new() } }

/// Which setting does the ini line name? (target, value text). Keys are case-insensitive, blanks around '=' are fine.
fn parse_key(line: &str) -> Option<(Target, &str)> {
    let eq = line.find('=')?;
    let key: String = line[..eq].trim_end().chars().map(|c| c.to_ascii_lowercase()).collect();
    let t = if key == "loglevel" { Target::Default } else if key == "logfile" { Target::File }
        else if let Some(f) = key.strip_prefix("log.").and_then(Fac::from_name) { Target::Fac(f) } else { return None };
    let v = line[eq + 1..].trim_start_matches(' ');
    let v = v.split(' ').next().unwrap_or("");
    Some((t, &v[..v.len().min(15)]))
}

/// "[   12.345] I disk     text" (no newline).
pub fn format_line(e: &Entry, out: &mut dyn Write) {
    let name = FAC_NAMES.get(e.fac as usize).copied().unwrap_or("?");
    let letter = Level::from_u8(e.lvl).map_or('?', |l| l.letter());
    let _ = write!(out, "[{:5}.{:03}] {} {:<8} {}", e.ms / 1000, e.ms % 1000, letter, name, e.text());
}
pub fn line_string(e: &Entry) -> String { let mut s = String::new(); format_line(e, &mut s); s }

// ---- the global log and the logging macros
pub static KLOG: Klog = Klog::new();
pub fn global() -> &'static Klog { &KLOG }

/// Log into a given `Klog` (tests, or code that holds one): `klog_at!(log, Fac::Disk, Level::Info, "x {}", 1)`.
#[macro_export]
macro_rules! klog_at {
    ($log:expr, $fac:expr, $lvl:expr, $($arg:tt)*) => {{
        let l = $log;
        if l.on($fac, $lvl) { l.emit($fac, $lvl, format_args!($($arg)*)); }
    }};
}
#[macro_export]
macro_rules! klog { ($fac:expr, $lvl:expr, $($arg:tt)*) => { $crate::klog_at!($crate::klog::global(), $fac, $lvl, $($arg)*) }; }
#[macro_export]
macro_rules! klog_crit { ($fac:expr, $($arg:tt)*) => { $crate::klog!($fac, $crate::klog::Level::Critical, $($arg)*) }; }
#[macro_export]
macro_rules! klog_err { ($fac:expr, $($arg:tt)*) => { $crate::klog!($fac, $crate::klog::Level::Error, $($arg)*) }; }
#[macro_export]
macro_rules! klog_warn { ($fac:expr, $($arg:tt)*) => { $crate::klog!($fac, $crate::klog::Level::Warning, $($arg)*) }; }
#[macro_export]
macro_rules! klog_info { ($fac:expr, $($arg:tt)*) => { $crate::klog!($fac, $crate::klog::Level::Info, $($arg)*) }; }
#[macro_export]
macro_rules! klog_debug { ($fac:expr, $($arg:tt)*) => { $crate::klog!($fac, $crate::klog::Level::Debug, $($arg)*) }; }
#[macro_export]
macro_rules! klog_verb { ($fac:expr, $($arg:tt)*) => { $crate::klog!($fac, $crate::klog::Level::Verbose, $($arg)*) }; }

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::boxed::Box;
    use std::cell::Cell as StdCell;

    thread_local! { static FAKE_MS: StdCell<u64> = const { StdCell::new(0) }; static SINK_RUNS: StdCell<u32> = const { StdCell::new(0) }; }
    fn clock() -> u64 { FAKE_MS.with(|c| c.get()) }
    fn set_ms(v: u64) { FAKE_MS.with(|c| c.set(v)); }
    fn new_log() -> Box<Klog> { let k = Box::new(Klog::new()); k.init(Some(clock)); k }

    #[test]
    fn layout_is_the_c_entry() {
        assert_eq!(core::mem::size_of::<Entry>(), 128);
        assert_eq!(core::mem::offset_of!(Entry, ms), 8);
        assert_eq!(core::mem::offset_of!(Entry, text), 16);
    }

    #[test]
    fn formatter_never_overruns() {
        let k = new_log();
        k.emit(Fac::App, Level::Info, format_args!("{} {:>5}|{:<5}|{:05}|{:x}", "a", 42, 42, -42, 255));
        let mut e = [Entry::EMPTY; 1];
        k.read(0, &mut e);
        assert_eq!(e[0].text(), "a    42|42   |-0042|ff");
        k.emit(Fac::App, Level::Info, format_args!("{}", "x".repeat(300)));
        k.read(1, &mut e);
        assert_eq!(e[0].len as usize, TEXT - 1);
        assert_eq!(e[0].text().len(), TEXT - 1);
    }

    #[test]
    fn names_and_levels() {
        assert_eq!(Fac::from_name("DISK"), Some(Fac::Disk));
        assert_eq!(Fac::from_name("nope"), None);
        assert_eq!(Fac::App.name(), "app");
        assert_eq!(Fac::from_index(FAC_COUNT), None);
        for (n, c) in FAC_NAMES.iter().zip(FAC_CSTRS) { assert_eq!(c.last(), Some(&0)); assert_eq!(&c[..c.len() - 1], n.as_bytes()); }
        let p = |s| Level::parse(s);
        assert_eq!(p("critical"), Some(Level::Critical));
        assert_eq!(p("Warning"), Some(Level::Warning));
        assert_eq!(p("warn"), Some(Level::Warning));
        assert_eq!(p("err"), Some(Level::Error));
        assert_eq!(p("3"), Some(Level::Info));
        assert_eq!(p("x"), None);
        assert_eq!(p(""), None);
        assert_eq!(p("d"), Some(Level::Debug));
        assert_eq!(Level::Error.letter(), 'E');
        assert_eq!(Level::Verbose.name(), "verbose");
    }

    #[test]
    fn filtering_and_overrides() {
        let k = new_log();
        assert!(k.on(Fac::Disk, Level::Info) && !k.on(Fac::Disk, Level::Debug));
        let mut side = 0;
        klog_at!(&*k, Fac::Disk, Level::Debug, "never {}", { side += 1; side });
        assert_eq!((side, k.total()), (0, 0));                     // filtered: arguments are not even evaluated
        k.set_level(Target::Fac(Fac::Disk), Some(Level::Debug));
        klog_at!(&*k, Fac::Disk, Level::Debug, "now {}", { side += 1; side });
        assert_eq!((side, k.total()), (1, 1));
        assert!(!k.on(Fac::Fs, Level::Debug));
        k.set_level(Target::Fac(Fac::Disk), None);
        assert!(!k.on(Fac::Disk, Level::Debug) && k.override_of(Fac::Disk).is_none());
        k.set_level(Target::Default, Some(Level::Warning));
        assert!(!k.on(Fac::Fs, Level::Info) && k.on(Fac::Fs, Level::Error));
        k.set_level(Target::Fac(Fac::Fs), Some(Level::Verbose));
        assert!(k.on(Fac::Fs, Level::Verbose) && !k.on(Fac::Gui, Level::Info));
        k.set_all(Level::Debug);
        assert!(k.on(Fac::Gui, Level::Debug) && k.override_of(Fac::Fs).is_none());
        assert!(!k.set_level(Target::Default, None) && !k.set_level(Target::File, None));
        k.set_level(Target::File, Some(Level::Warning));
        assert_eq!(k.level(Target::File), Level::Warning);
    }

    #[test]
    fn reading_and_lines() {
        set_ms(100);
        let k = new_log();
        set_ms(1234);
        klog_at!(&*k, Fac::Kernel, Level::Info, "boot {}", "ok");
        set_ms(5678);
        klog_at!(&*k, Fac::Exec, Level::Error, "exit {}", 3);
        k.write(Fac::App, Level::Critical, "tab\there\nline");
        let mut e = [Entry::EMPTY; 16];
        let (n, next) = k.read(0, &mut e);
        assert_eq!((n, next), (3, 3));
        assert_eq!((e[0].seq, e[0].ms, e[0].fac, e[0].len), (0, 1134, Fac::Kernel as u8, 7));
        assert_eq!(e[1].ms, 5578);
        assert_eq!(e[2].text(), "tab here line");
        assert_eq!(k.read(next, &mut e), (0, 3));
        klog_at!(&*k, Fac::Disk, Level::Warning, "more");
        let (n, next) = k.read(3, &mut e);
        assert_eq!((n, next, e[0].text()), (1, 4, "more"));
        assert_eq!(k.read(1, &mut e[..1]), (1, 2));
        k.read(0, &mut e[..1]);
        assert_eq!(line_string(&e[0]), "[    1.134] I kernel   boot ok");
        set_ms(1_000_000);
        klog_at!(&*k, Fac::Gui, Level::Info, "late");
        k.read(4, &mut e[..1]);
        assert_eq!(line_string(&e[0]), "[  999.900] I gui      late");
    }

    #[test]
    fn wrapping_busy_and_clear() {
        let k = new_log();
        for i in 0..SLOTS + 10 { klog_at!(&*k, Fac::Fs, Level::Info, "m{}", i); }
        assert_eq!((k.total(), k.oldest(), k.dropped()), (SLOTS as u64 + 10, 10, 10));
        let mut e = [Entry::EMPTY; 8];
        let (n, next) = k.read(0, &mut e);                          // cursor 0 was overwritten: resume at the oldest
        assert_eq!((n, e[0].seq, e[0].text(), next), (8, 10, "m10", 18));
        let (n, next) = k.read(SLOTS as u64 + 8, &mut e);
        assert_eq!((n, e[0].text(), e[1].text(), next), (2, "m1032", "m1033", SLOTS as u64 + 10));
        // a slot being rewritten is skipped
        k.slot_write((SLOTS + 9) % SLOTS, |s| s.seq = u64::MAX);
        let (n, _) = k.read(SLOTS as u64 + 8, &mut e);
        assert_eq!((n, e[0].text()), (1, "m1032"));
        k.slot_write((SLOTS + 9) % SLOTS, |s| s.seq = SLOTS as u64 + 9);
        // a writer that finds the busy flag set drops its entry and counts it
        let (before, tot) = (k.dropped(), k.total());
        k.busy.store(true, Relaxed);
        klog_at!(&*k, Fac::Fs, Level::Info, "refused");
        k.busy.store(false, Relaxed);
        assert_eq!((k.total(), k.dropped()), (tot, before + 1));
        k.clear();
        assert_eq!((k.read(0, &mut e).0, k.oldest() == k.total()), (0, true));
        klog_at!(&*k, Fac::Fs, Level::Info, "after clear");
        assert_eq!((k.read(0, &mut e).0, e[0].text()), (1, "after clear"));
    }

    fn test_sink(k: &Klog) {
        SINK_RUNS.with(|c| c.set(c.get() + 1));
        klog_at!(k, Fac::Disk, Level::Error, "failure inside the sink");   // must not recurse into another flush
    }
    #[test]
    fn sink_runs_at_safe_points_only() {
        SINK_RUNS.with(|c| c.set(0));
        let runs = || SINK_RUNS.with(|c| c.get());
        let k = new_log();
        k.set_sink(Some(test_sink));
        klog_at!(&*k, Fac::Disk, Level::Info, "plain");
        assert_eq!(runs(), 0);                                         // informational entries wait for a safe point
        klog_at!(&*k, Fac::Disk, Level::Error, "boom");
        assert_eq!((runs(), k.total()), (1, 3));                       // errors flush at once; the sink's own error is only stored
        k.enter_callback(); klog_at!(&*k, Fac::Disk, Level::Critical, "from a callback"); k.leave_callback();
        assert_eq!(runs(), 1);                                         // never from a firmware callback
        k.flush(); assert_eq!(runs(), 2);
        k.set_sink(None); klog_at!(&*k, Fac::Disk, Level::Error, "no sink"); k.flush(); assert_eq!(runs(), 2);
    }

    #[test]
    fn ini_keys() {
        let k = new_log();
        let ini = "theme=blue\nloglevel=warning\nresolution=1920x1200\nlog.disk=debug\nlogfile=error\nLOG.GUI = verbose\nlog.nosuch=debug\nloglevel=bogus\n";
        assert_eq!(k.config_apply(ini), 4);
        assert_eq!((k.level(Target::Default), k.level(Target::Fac(Fac::Disk)), k.level(Target::File)), (Level::Warning, Level::Debug, Level::Error));
        assert_eq!((k.level(Target::Fac(Fac::Fs)), k.level(Target::Fac(Fac::Gui))), (Level::Warning, Level::Verbose));
        let out = k.config_rewrite(ini, 512);
        for keep in ["theme=blue\n", "resolution=1920x1200\n", "log.nosuch=debug\n", "loglevel=warning\n", "logfile=error\n", "log.disk=debug\n", "log.gui=verbose\n"] {
            assert!(out.contains(keep), "{keep} missing in {out}");
        }
        assert!(!out.contains("bogus") && !out.contains("LOG.GUI"));
        k.set_all(Level::Info); k.set_level(Target::File, Some(Level::Info));
        assert_eq!(k.config_rewrite(ini, 0), "");                       // no room: nothing written
        let again = k.config_rewrite(&out, 512);
        assert!(again.contains("theme=blue\n") && !again.contains("loglevel=") && !again.contains("log.disk") && !again.contains("logfile"));
        assert_eq!(k.config_rewrite("", 512), "");
        k.set_level(Target::Fac(Fac::App), Some(Level::Verbose));
        assert_eq!(k.config_rewrite("a=b\r\nc=d", 512), "a=b\nc=d\nlog.app=verbose\n");
    }
}
