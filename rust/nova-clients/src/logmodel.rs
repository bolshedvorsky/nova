//! The Log Console's model (the C `libs/logmodel`, written again here, independent of any other Rust log viewer): a local
//! copy of the kernel log fetched through services v4, the level / facility filters and the text of a line.
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use nova_gui::{LogRecord, LogSource};

/// Entries kept locally (the kernel ring holds 1024).
pub const CAP: usize = 4096;
pub const LEVELS: i32 = 6;
const LEVEL_NAMES: [&str; 6] = ["critical", "error", "warning", "info", "debug", "verbose"];
const LEVEL_LETTERS: &[u8; 6] = b"CEWIDV";

pub fn level_name(l: i32) -> &'static str { if (0..LEVELS).contains(&l) { LEVEL_NAMES[l as usize] } else { "?" } }
pub fn level_letter(l: i32) -> char { if (0..LEVELS).contains(&l) { LEVEL_LETTERS[l as usize] as char } else { '?' } }

pub struct LogModel {
    /// every entry fetched so far, oldest first
    pub entries: Vec<LogRecord>,
    /// indices into `entries` of the entries that pass the filters
    pub vis: Vec<usize>,
    cursor: u64,
    /// show entries with level <= maxlvl (5 = everything)
    pub maxlvl: i32,
    /// only this facility id, -1 = all
    pub fac: i32,
    pub facilities: Vec<String>,
    /// entries the kernel overwrote before we fetched them
    pub lost: i32,
}

impl LogModel {
    /// Reads the facility list and fetches everything.
    pub fn new(src: &mut dyn LogSource) -> LogModel {
        let mut facilities = Vec::new();
        while let Some(f) = src.facility(facilities.len()) { facilities.push(f); }
        let mut m = LogModel { entries: Vec::new(), vis: Vec::new(), cursor: 0, maxlvl: LEVELS - 1, fac: -1, facilities, lost: 0 };
        m.poll(src);
        m
    }
    pub fn nfac(&self) -> i32 { self.facilities.len() as i32 }
    fn passes(&self, e: &LogRecord) -> bool { e.level as i32 <= self.maxlvl && (self.fac < 0 || e.facility as i32 == self.fac) }
    pub fn refilter(&mut self) {
        let v: Vec<usize> = (0..self.entries.len()).filter(|&i| self.passes(&self.entries[i])).collect();
        self.vis = v;
    }
    /// Fetch new entries; returns how many were added (filters updated).
    pub fn poll(&mut self, src: &mut dyn LogSource) -> usize {
        let (mut added, mut trimmed) = (0, false);
        loop {
            let (batch, next) = src.read(self.cursor, 32);
            if batch.is_empty() { self.cursor = next; break; }
            if batch[0].seq > self.cursor && !self.entries.is_empty() { self.lost += (batch[0].seq - self.cursor) as i32; }   // a gap: the kernel dropped entries
            let got = batch.len();
            for r in batch {
                if self.entries.len() == CAP { self.entries.drain(..CAP / 4); trimmed = true; }
                self.entries.push(r);
            }
            added += got;
            if next == self.cursor { break; }
            self.cursor = next;
        }
        if trimmed { self.refilter(); }
        else {
            for i in self.entries.len().saturating_sub(added)..self.entries.len() { if self.passes(&self.entries[i]) { self.vis.push(i); } }
        }
        added
    }
    pub fn fac_name(&self, fac: i32) -> &str { self.facilities.get(fac as usize).map(|s| s.as_str()).unwrap_or("?") }
    /// "[   12.345] I disk     text"
    pub fn line(&self, e: &LogRecord) -> String {
        format!("[{:5}.{:03}] {} {:<8} {}", e.ms / 1000, e.ms % 1000, level_letter(e.level as i32), self.fac_name(e.facility as i32), e.text)
    }
    /// Ask the kernel to forget everything, and drop our copy.
    pub fn clear(&mut self, src: &mut dyn LogSource) { src.clear(); self.entries.clear(); self.vis.clear(); self.lost = 0; }
}
