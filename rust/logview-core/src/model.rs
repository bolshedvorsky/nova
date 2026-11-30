//! The viewer's model (port of libs/logmodel): a local copy of the kernel log fetched through a `LogSource`, the level /
//! facility / search filters, and the text of a line.
use alloc::string::String;
use alloc::vec::Vec;

/// One kernel log record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry { pub seq: u64, pub ms: u32, pub facility: u8, pub level: u8, pub text: String }

/// Where the log comes from: the kernel's services protocol on the real system, a fake in the tests.
pub trait LogSource {
    /// Up to `max` entries with `seq >= cursor`, and the cursor to continue with. Entries the kernel overwrote before they
    /// were read are skipped (the first `seq` returned shows the gap).
    fn read(&mut self, cursor: u64, max: usize) -> (Vec<Entry>, u64);
    /// Name of facility number `i`, None past the last.
    fn facility(&mut self, i: usize) -> Option<String>;
    /// Ask the kernel to forget everything written so far (the sequence numbers go on).
    fn clear(&mut self);
    /// Wait a little (about 50 ms) when there is nothing to do; the tests let a new entry arrive here.
    fn sleep(&mut self);
}

/// Entries kept locally (the kernel ring holds 1024).
pub const CAP: usize = 4096;

pub struct LogModel {
    /// every entry fetched so far, oldest first
    pub e: Vec<Entry>,
    /// indices into `e` of the entries that pass the filters
    pub vis: Vec<usize>,
    /// next sequence number to ask the kernel for
    pub cursor: u64,
    /// show entries with level <= maxlvl (5 = everything)
    pub maxlvl: u8,
    /// only this facility id, None = all
    pub fac: Option<usize>,
    /// text to find (case-insensitive); "" = none
    pub search: String,
    /// number of facilities the kernel knows
    pub nfac: usize,
    /// entries the kernel overwrote before we fetched them
    pub lost: u64,
    names: Vec<String>,
}

fn contains_ci(hay: &str, needle: &str) -> bool {
    needle.is_empty() || hay.to_ascii_lowercase().contains(&needle.to_ascii_lowercase())
}

impl LogModel {
    /// Reads the facility list and fetches everything the kernel has.
    pub fn new<S: LogSource>(src: &mut S) -> LogModel {
        let mut names = Vec::new();
        while let Some(n) = src.facility(names.len()) { names.push(n); }
        let mut m = LogModel { e: Vec::new(), vis: Vec::new(), cursor: 0, maxlvl: 5, fac: None, search: String::new(),
                               nfac: names.len(), lost: 0, names };
        m.poll(src);
        m
    }

    pub fn n(&self) -> usize { self.e.len() }
    pub fn nvis(&self) -> usize { self.vis.len() }

    fn passes(&self, e: &Entry) -> bool { e.level <= self.maxlvl && self.fac.map_or(true, |f| e.facility as usize == f) }

    /// After changing `maxlvl` / `fac`.
    pub fn refilter(&mut self) {
        let v: Vec<usize> = (0..self.e.len()).filter(|&i| self.passes(&self.e[i])).collect();
        self.vis = v;
    }

    /// Fetch new entries; returns how many were added (filters updated).
    pub fn poll<S: LogSource>(&mut self, src: &mut S) -> usize {
        let (mut added, mut trimmed) = (0usize, false);
        loop {
            let (got, next) = src.read(self.cursor, 32);
            if got.is_empty() { self.cursor = next; break; }
            if got[0].seq > self.cursor && !self.e.is_empty() { self.lost += got[0].seq - self.cursor; }   // a gap: the kernel dropped entries
            added += got.len();
            for e in got {
                if self.e.len() == CAP { self.e.drain(..CAP / 4); trimmed = true; }
                self.e.push(e);
            }
            if next == self.cursor { break; }
            self.cursor = next;
        }
        if trimmed { self.refilter(); } else {
            for i in self.e.len().saturating_sub(added)..self.e.len() { if self.passes(&self.e[i]) { self.vis.push(i); } }
        }
        added
    }

    /// "kernel" .. "app"; "?" if unknown.
    pub fn fac_name(&self, fac: usize) -> &str { self.names.get(fac).map_or("?", |s| s.as_str()) }

    /// `[   12.345] I disk     text`
    pub fn line(&self, e: &Entry) -> String {
        alloc::format!("[{:5}.{:03}] {} {:<8} {}", e.ms / 1000, e.ms % 1000, level_letter(e.level), self.fac_name(e.facility as usize), e.text)
    }

    /// Does the entry contain the search text (in its text or its facility name)?
    pub fn is_match(&self, e: &Entry) -> bool {
        !self.search.is_empty() && (contains_ci(&e.text, &self.search) || contains_ci(self.fac_name(e.facility as usize), &self.search))
    }

    /// The next visible entry (index into `vis`) that matches, searching from `from` exclusive in direction `dir` (+1 / -1).
    pub fn find(&self, from: isize, dir: isize) -> Option<usize> {
        if self.search.is_empty() { return None; }
        let mut i = from + dir;
        while i >= 0 && (i as usize) < self.vis.len() {
            if self.is_match(&self.e[self.vis[i as usize]]) { return Some(i as usize); }
            i += dir;
        }
        None
    }

    /// Ask the kernel to forget everything, and drop our copy.
    pub fn clear<S: LogSource>(&mut self, src: &mut S) {
        src.clear();                         // the kernel keeps its sequence numbers: our cursor stays valid
        self.e.clear(); self.vis.clear(); self.lost = 0;
    }
}

pub fn level_name(level: u8) -> &'static str {
    ["critical", "error", "warning", "info", "debug", "verbose"].get(level as usize).copied().unwrap_or("?")
}

pub fn level_letter(level: u8) -> char { b"CEWIDV".get(level as usize).map_or('?', |&b| b as char) }
