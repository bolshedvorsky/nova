//! The write-back cache between the RAM store and the disk. File writes are queued, several writes of one file become one,
//! and `flush` puts them on the disk. The kernel flushes after every command line, before a program starts (programs read
//! the disk directly), before a directory is scanned, before reboot/shutdown and on `sync`.
//!
//! Order is kept where it matters: a delete first flushes everything queued, so a move (copy, then delete the source)
//! never removes the old file while the new one exists only in memory. What is queued is lost if the machine stops in the
//! middle of a command. A failed write is only known at flush time: `flush` returns the
//! path and the store keeps the data, warns and retries (`Store::sync`).
use crate::disk::{Backend, DirItem};
use crate::klog::Fac;
use crate::{klog_debug, klog_err};
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// Queued bytes above this are written at once.
pub const LIMIT: usize = 1024 * 1024;

pub struct Cache<B: Backend> {
    inner: B,
    /// False = write-through (boot, or `cache=writethrough` in nova.ini).
    deferred: bool,
    queue: Vec<(String, Vec<u8>)>,
    failed: Vec<String>,
}

impl<B: Backend> Cache<B> {
    pub fn new(inner: B) -> Cache<B> { Cache { inner, deferred: false, queue: Vec::new(), failed: Vec::new() } }
    fn position(&self, path: &str) -> Option<usize> { self.queue.iter().position(|(p, _)| p.eq_ignore_ascii_case(path)) }
    fn write_out(&mut self) {
        for (path, data) in core::mem::take(&mut self.queue) {
            if self.inner.save(&path, &data) { klog_debug!(Fac::Disk, "wrote back /{} ({} bytes)", path, data.len()); }
            else { klog_err!(Fac::Disk, "write of /{} failed ({} bytes): kept in RAM only", path, data.len()); self.failed.push(path); }
        }
    }
}

impl<B: Backend> Backend for Cache<B> {
    fn save(&mut self, path: &str, data: &[u8]) -> bool {
        self.failed.retain(|p| !p.eq_ignore_ascii_case(path));           // an older failure is superseded
        if !self.deferred { return self.inner.save(path, data); }
        match self.position(path) { Some(i) => self.queue[i].1 = data.to_vec(), None => self.queue.push((path.to_string(), data.to_vec())) }
        if self.queue.iter().map(|(_, d)| d.len()).sum::<usize>() > LIMIT { self.write_out(); }
        true
    }
    fn mkdir(&mut self, path: &str) -> bool { self.inner.mkdir(path) }
    fn delete(&mut self, path: &str) -> bool {
        let queued = self.position(path).map(|i| self.queue.remove(i)).is_some();
        self.write_out();
        self.failed.retain(|p| !p.eq_ignore_ascii_case(path));
        self.inner.delete(path) || queued                 // a file that never reached the disk is gone too
    }
    fn scan_dir(&mut self, path: &str) -> Option<Vec<DirItem>> { self.write_out(); self.inner.scan_dir(path) }
    fn read(&mut self, path: &str, size: usize) -> Option<Vec<u8>> {
        match self.position(path) { Some(i) => Some(self.queue[i].1.clone()), None => self.inner.read(path, size) }
    }
    fn recover(&mut self) { self.inner.recover(); }
    fn flush(&mut self) -> Vec<String> { self.write_out(); core::mem::take(&mut self.failed) }
    fn set_deferred(&mut self, on: bool) { if !on { self.write_out(); } self.deferred = on; }
}
