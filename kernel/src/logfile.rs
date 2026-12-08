//! The file side of logging: the `/var/log/nova.log` sink and the nova.ini log keys (port of src/kernel/logfile.c).
//!
//! Entries are appended to /var/log/nova.log at safe flush points (after every shell command, when a program exits, on an error
//! or critical entry, at `log save`), never from a firmware callback and never once per message: one flush opens the file
//! once, formats every pending entry at or above the file threshold into a 4 KiB buffer and writes the buffer in as few
//! calls as possible. At boot the previous log is copied to /var/log/nova.log.1 and a fresh one is started; a file past
//! `LOG_MAX` is rotated the same way. A write error switches the file sink off (one error entry says so) until
//! `log save` retries, so a full or read-only disk can never make logging loop.
//!
//! The volume is reached through the `Volume` trait: the firmware file protocol on the machine (`disk::FirmwareVolume`),
//! a fake in the host tests. It takes `&self` so a sink that runs inside another volume call never double-borrows.
use crate::klog::{self, Entry, Fac, Klog, Level, Target};
use crate::klog_at;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::Cell;

pub const LOG_MAX: usize = 200_000;
pub const LOG_NAME: &str = "var/log/nova.log";
pub const LOG_OLD: &str = "var/log/nova.log.1";
pub const INI: &str = "etc/nova.ini";
const BATCH: usize = 4096;

/// How a file is opened.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode { Read, ReadWrite, Create }

/// An open file; closed on drop.
pub trait VolFile {
    fn read(&mut self, buf: &mut [u8]) -> Option<usize>;
    /// All bytes written or false.
    fn write(&mut self, data: &[u8]) -> bool;
    fn seek_end(&mut self);
    /// Delete the file (consumes the handle).
    fn delete(self: Box<Self>);
}

/// The boot volume as the log (and nova.ini) need it: flat names in the root.
pub trait Volume {
    fn available(&self) -> bool;
    fn open(&self, name: &str, mode: Mode) -> Option<Box<dyn VolFile>>;
    fn remove(&self, name: &str) { if let Some(f) = self.open(name, Mode::ReadWrite) { f.delete(); } }
    fn read_file(&self, name: &str) -> Option<Vec<u8>> {
        let mut f = self.open(name, Mode::Read)?;
        let mut out = Vec::new();
        let mut chunk = [0u8; 1024];
        loop { match f.read(&mut chunk) { Some(0) | None => break, Some(n) => out.extend_from_slice(&chunk[..n]) } }
        Some(out)
    }
    /// Replace a whole file.
    fn write_file(&self, name: &str, data: &[u8]) -> bool {
        self.remove(name);
        match self.open(name, Mode::Create) { Some(mut f) => f.write(data), None => false }
    }
}

/// A volume that is not there (host builds, no disk).
pub struct NoVolume;
impl Volume for NoVolume {
    fn available(&self) -> bool { false }
    fn open(&self, _: &str, _: Mode) -> Option<Box<dyn VolFile>> { None }
}

pub struct Logfile {
    cursor: Cell<u64>,         // next sequence number to consider
    bytes: Cell<usize>,        // size of /var/log/nova.log as far as we know
    failed: Cell<bool>,        // file sink off after a write error
    active: Cell<bool>,        // init ran
    last_written: Cell<i32>,   // entries written by the latest flush
    busy: Cell<bool>,
}
// SAFETY: single-threaded kernel; never used from a firmware callback (flush runs at safe points only).
unsafe impl Sync for Logfile {}

/// The kernel's log file state. Owner: this module.
pub static LOGFILE: Logfile = Logfile::new();
pub fn global() -> &'static Logfile { &LOGFILE }

/// The sink the kernel installs in `Klog` (flushes through the system volume).
pub fn sink(log: &Klog) { LOGFILE.flush(log, crate::platform::system_volume()); }

/// Batches lines for one flush; tracks what is durably on the disk.
struct Batch<'a> { h: &'a mut dyn VolFile, buf: Vec<u8>, ok: bool, added_end: u64, durable: u64, bytes: usize }
impl Batch<'_> {
    fn write_out(&mut self) -> bool {
        if self.buf.is_empty() { return true; }
        if !self.h.write(&self.buf) { return false; }
        self.bytes += self.buf.len(); self.buf.clear(); self.durable = self.added_end;
        true
    }
    /// Add one complete line; the buffer is written first when it would not fit, so a write never splits an entry.
    fn add(&mut self, line: &str, end_seq: u64) {
        if !self.ok { return; }
        if self.buf.len() + line.len() > BATCH { self.ok = self.write_out(); }
        if !self.ok { return; }
        self.buf.extend_from_slice(line.as_bytes());
        self.added_end = end_seq;
    }
}

impl Logfile {
    pub const fn new() -> Logfile {
        Logfile { cursor: Cell::new(0), bytes: Cell::new(0), failed: Cell::new(false), active: Cell::new(false), last_written: Cell::new(0), busy: Cell::new(false) }
    }
    pub fn failed(&self) -> bool { self.failed.get() }

    /// Boot: apply the log keys of nova.ini (`ini` text), move the previous log aside, install the sink and write what boot
    /// already logged.
    pub fn init(&self, log: &Klog, vol: &dyn Volume, ini: &str, sink: fn(&Klog)) {
        log.config_apply(ini);
        self.active.set(true); self.failed.set(false); self.cursor.set(0); self.bytes.set(0);
        log.set_sink(Some(sink));
        self.rotate(log, vol);
        log.flush();
    }

    /// Copy the current log to LOG_OLD and delete it (the firmware's file protocol has no simple rename).
    fn rotate(&self, log: &Klog, vol: &dyn Volume) {
        let Some(mut inf) = vol.open(LOG_NAME, Mode::Read) else { self.bytes.set(0); return };
        vol.remove(LOG_OLD);
        let mut out = vol.open(LOG_OLD, Mode::Create);
        let mut ok = out.is_some();
        let mut chunk = [0u8; 4096];
        while ok {
            match inf.read(&mut chunk) {
                Some(n) if n > 0 => ok = out.as_mut().is_some_and(|o| o.write(&chunk[..n])),
                _ => break,
            }
        }
        drop(out); drop(inf);
        if ok {
            vol.remove(LOG_NAME); self.bytes.set(0);
            klog_at!(log, Fac::Disk, Level::Info, "previous log moved to /{}", LOG_OLD);
        } else {
            klog_at!(log, Fac::Disk, Level::Warning, "could not rotate /{}: appending to it", LOG_NAME);
        }
    }

    /// `log save`: flush now, retrying after an error. Entries written, or -1 on failure.
    pub fn save(&self, log: &Klog, vol: &dyn Volume) -> i32 {
        if !self.active.get() { return -1; }
        self.failed.set(false); self.last_written.set(0);
        self.flush(log, vol);
        if self.failed.get() { -1 } else { self.last_written.get() }
    }

    /// `log save-config`: write the current thresholds into nova.ini (other keys are kept). A full disk leaves the old
    /// file: the new one is written beside it first, and stays there (boot puts it in place) if the second write fails.
    pub fn save_config(&self, log: &Klog, vol: &dyn Volume) -> bool {
        let old = vol.read_file(INI).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        let new = log.config_rewrite(&old, 2048);
        let beside = alloc::format!("{}{}", INI, nova_fs::SAVING);
        if !vol.write_file(&beside, new.as_bytes()) { vol.remove(&beside); return false; }
        if !vol.write_file(INI, new.as_bytes()) { vol.remove(INI); return false; }
        vol.remove(&beside);
        true
    }

    /// Append every pending entry at or above the file threshold. Runs only at a safe point.
    pub fn flush(&self, log: &Klog, vol: &dyn Volume) {
        if self.busy.replace(true) { return; }
        self.flush_inner(log, vol);
        self.busy.set(false);
    }

    fn flush_inner(&self, log: &Klog, vol: &dyn Volume) {
        let total = log.total();
        self.last_written.set(0);
        if !self.active.get() || self.failed.get() || !vol.available() || self.cursor.get() >= total { return; }
        if self.bytes.get() > LOG_MAX { self.rotate(log, vol); }
        let Some(mut h) = vol.open(LOG_NAME, Mode::Create) else {
            self.failed.set(true);
            klog_at!(log, Fac::Disk, Level::Error, "cannot open /{}: file logging off (log save retries)", LOG_NAME);
            return;
        };
        h.seek_end();
        let mut cursor = self.cursor.get();
        let mut b = Batch { h: &mut *h, buf: Vec::with_capacity(BATCH), ok: true, added_end: cursor, durable: cursor, bytes: self.bytes.get() };
        if log.oldest() > cursor {                               // entries were overwritten before they reached the disk
            cursor = log.oldest();
            b.add(&alloc::format!("-- {} log entries lost before they were written --\n", cursor - self.cursor.get()), cursor);
        }
        let lim = log.level(Target::File);
        let mut written = 0;
        let mut e = [Entry::EMPTY; 8];
        while b.ok && cursor < total {
            let (got, next) = log.read(cursor, &mut e);
            cursor = next;
            for ent in e.iter().take(got) {
                if !b.ok { break; }
                if ent.lvl > lim as u8 { b.added_end = ent.seq + 1; continue; }
                let mut line = klog::line_string(ent);
                line.push('\n');
                b.add(&line, ent.seq + 1);
                written += 1;
            }
            if b.ok { b.added_end = cursor; }                    // skipped (overwritten) slots count as handled
        }
        if b.ok { b.ok = b.write_out(); }
        let (ok, durable, bytes) = (b.ok, b.durable, b.bytes);
        drop(h);
        self.bytes.set(bytes);
        if !ok {
            self.cursor.set(durable); self.failed.set(true);
            klog_at!(log, Fac::Disk, Level::Error, "write to /{} failed: file logging off (log save retries)", LOG_NAME);
            return;
        }
        self.cursor.set(cursor);
        self.last_written.set(written);
    }
}
impl Default for Logfile { fn default() -> Self { Logfile::new() } }
