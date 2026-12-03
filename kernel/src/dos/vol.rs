//! File-system helpers of the DOS commands, all written against `nova_fs::Fs` (so they run on the firmware volume, the
//! RAM store or a host directory alike): path lookup with the stored letter case, wildcard matching, sorted directory
//! listings, small-file reading with the C kernel's size limits.
use crate::dos;
use alloc::string::String;
use alloc::vec::Vec;
use nova_fs::{path, DirEntry, Fs};

/// Largest file the shell commands work on (the store's `FILESZ`); bigger files are "big": listed, run, deleted, never read.
pub const FILE_MAX: u64 = crate::store::FILESZ as u64;
/// Entries `chkdsk` reports the volume can hold (the C store's `MAXFILES`).
pub const MAX_ENTRIES: usize = crate::store::MAXFILES;
/// Longest path the commands accept.
pub const PATH_MAX: usize = 260;
const LIST_MAX: usize = 4096;

/// A file or directory found on the volume: its path with the stored letter case.
pub struct Found { pub abs: String, pub is_dir: bool, pub size: u64 }
impl Found {
    /// The C store's file name: the path without the leading '/'.
    pub fn rel(&self) -> &str { self.abs.trim_start_matches('/') }
    pub fn big(&self) -> bool { !self.is_dir && self.size > FILE_MAX }
}

/// A typed path made absolute against the shell's cwd.
pub fn abs(arg: &str) -> Option<String> { path::normalize(&dos::cwd(), arg, PATH_MAX) }

/// Look a typed path up, returning it with the case it is stored with (`None` when a component is missing).
pub fn lookup(fs: &mut dyn Fs, arg: &str) -> Option<Found> { canon(fs, &abs(arg)?) }

/// `lookup` for an absolute path.
pub fn canon(fs: &mut dyn Fs, abs: &str) -> Option<Found> {
    if abs == "/" { return Some(Found { abs: String::from("/"), is_dir: true, size: 0 }); }
    let mut cur = String::from("/");
    let mut last: Option<DirEntry> = None;
    for comp in abs.split('/').filter(|c| !c.is_empty()) {
        let e = fs.list(&cur, LIST_MAX).ok()?.into_iter().find(|e| path::eq_ci(&e.name, comp))?;
        cur = path::join(&cur, &e.name);
        last = Some(e);
    }
    last.map(|e| Found { abs: cur, is_dir: e.is_dir, size: e.size })
}

/// Directories first, then by name without regard to case.
pub fn sort_entries(v: &mut [DirEntry]) { v.sort_by(|x, y| y.is_dir.cmp(&x.is_dir).then(path::cmp_ci(&x.name, &y.name))); }

pub fn list_sorted(fs: &mut dyn Fs, dir: &str) -> Vec<DirEntry> {
    let mut v = fs.list(dir, LIST_MAX).unwrap_or_default();
    sort_entries(&mut v);
    v
}

/// `*` and `?` wildcards, letter case ignored.
pub fn wild(p: &[u8], s: &[u8]) -> bool {
    match p.split_first() {
        None => s.is_empty(),
        Some((b'*', rest)) => { let mut rest = rest; while let [b'*', r @ ..] = rest { rest = r; } rest.is_empty() || (0..=s.len()).any(|i| wild(rest, &s[i..])) }
        Some((c, rest)) => match s.split_first() {
            Some((x, srest)) => (*c == b'?' || c.eq_ignore_ascii_case(x)) && wild(rest, srest),
            None => false,
        },
    }
}
pub fn has_wild(s: &str) -> bool { s.contains(['*', '?']) }

/// Split a pattern into (absolute directory, name pattern); the name defaults to `*`.
pub fn split_pat(pat: &str) -> Option<(String, String)> {
    let (dir, base) = match pat.rfind(['/', '\\']) {
        None => (dos::cwd(), pat),
        Some(i) => (abs(if i == 0 { "/" } else { &pat[..i] })?, &pat[i + 1..]),
    };
    Some((dir, String::from(if base.is_empty() { "*" } else { base })))
}

/// The entries of the pattern's directory that match it, sorted (directories first).
pub fn matches(fs: &mut dyn Fs, pat: &str) -> Option<(String, Vec<DirEntry>)> {
    let (dir, base) = split_pat(pat)?;
    let dir = canon(fs, &dir).map_or(dir, |f| f.abs);               // stored letter case, like the C store
    let mut v = fs.list(&dir, LIST_MAX).unwrap_or_default();
    v.retain(|e| wild(base.as_bytes(), e.name.as_bytes()));
    sort_entries(&mut v);
    Some((dir, v))
}

/// The whole content of a small file (`None` when it cannot be read).
pub fn read_small(fs: &mut dyn Fs, abs: &str) -> Option<Vec<u8>> { nova_fs::read_file(fs, abs, FILE_MAX as usize).ok() }

/// Text for a byte string: UTF-8 where valid, else the replacement character.
pub fn text(d: &[u8]) -> alloc::borrow::Cow<'_, str> { String::from_utf8_lossy(d) }

/// First blank-separated word and the rest (leading blanks skipped).
pub fn token(s: &str) -> (&str, &str) {
    let s = s.trim_start_matches([' ', '\t']);
    let end = s.find([' ', '\t']).unwrap_or(s.len());
    (&s[..end], s[end..].trim_start_matches([' ', '\t']))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memfs::MemFs;
    #[test]
    fn wildcards_tokens_and_lookup() {
        assert!(wild(b"*.c", b"Hello.C") && wild(b"h?llo*", b"hello.c") && wild(b"*", b"") && !wild(b"*.c", b"a.h") && wild(b"a*b*c", b"aXXbYYc"));
        assert_eq!(token("  a  b c"), ("a", "b c"));
        assert_eq!(token(""), ("", ""));
        let _g = crate::dos::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        dos::set_cwd("/");
        let mut fs = MemFs::new();
        fs.mkdir("/Proj"); fs.put("/Proj/Readme.TXT", b"x");
        let f = lookup(&mut fs, "proj/readme.txt").unwrap();
        assert_eq!((f.abs.as_str(), f.rel(), f.is_dir, f.size), ("/Proj/Readme.TXT", "Proj/Readme.TXT", false, 1));
        assert!(lookup(&mut fs, "proj/none").is_none() && lookup(&mut fs, "/").unwrap().is_dir);
        let (d, v) = matches(&mut fs, "proj\\*.txt").unwrap();
        assert_eq!((d.as_str(), v.len()), ("/Proj", 1));
    }
}
