//! The RAM file store (port of src/fs/fs.c) mirrored to the boot volume (port of src/kernel/disk.c's logic; the firmware
//! side is `disk`). OWNER: the phase-5 store agent.
//!
//! * `Store`: files and directories in RAM. Entries are named by their full path, '/'-separated, no leading slash, "" is
//!   the root (`"src/a.c"`), exactly like the C store; names are case-insensitive and keep the case they were created
//!   with. Limits: 4096 entries, 64 MB per file, paths shorter than 96 characters. Files over 256 KB on the disk are not
//!   loaded until opened (`load_big`) and are dropped again by the next rescan. Over 64 MB they are only listed (with their
//!   real size), deletable and executable. `mtime`: 0 = exists only in RAM, 1 = written by the kernel (time unknown), else a fingerprint of the
//!   disk's modification time (`disk::time_key`) used by `rescan` to notice changes behind the kernel's back.
//! * Changes go to the disk through a `disk::Backend` (none = RAM only, e.g. host tests), at once or write-back (`cache`).
//! * A write that fails (disk full) is never silent: the entry is `unsaved` (kept in RAM, retried by every `sync`), the
//!   shell warns (`warning`), `reboot`/`shutdown` refuse without `-f`, and a move keeps its source.
//! * `rescan` (also `load`, which is a scan of an empty store): add what is new on the disk, reload what changed, forget
//!   what vanished. Safety rules: every directory is read with a fresh handle; an enumeration that fails (or returns
//!   nothing while the store has disk-backed entries) forgets nothing; RAM-only entries survive; the rescan never
//!   deletes anything on the disk.
//! * `StoreFs` (in `storefs.rs`) implements `nova_fs::Fs` on a store: what the DOS layer receives as `Cx::fs`.
//! * The global store `STORE` and the free functions below are the kernel's entry points (`load`, `rescan`,
//!   `read_ini`/`write_ini`, `seed`, `chkdsk`).
mod storefs;
pub mod cache;
pub mod seed;

/// The directory layout of the boot volume, parents before children (see docs/FILESYSTEM.md).
pub const LAYOUT_DIRS: [&str; 10] = ["bin", "etc", "root", "tmp", "usr", "usr/share", "usr/share/games", "usr/src", "var", "var/log"];
pub use storefs::StoreFs;

use crate::disk::{time_key, Backend, DirItem};
use crate::global::Global;
use crate::klog::Fac;
use crate::{klog_debug, klog_err, klog_info, klog_warn};
use alloc::boxed::Box;
use alloc::collections::BTreeSet;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use nova_fs::{path, FsError, Time, ATTR_ARCHIVE, ATTR_DIRECTORY, ATTR_READ_ONLY};

pub const MAXFILES: usize = 4096;
/// Files up to this size are read into RAM at boot and on a rescan; bigger ones are loaded only when something opens them.
pub const LOAD_MAX: usize = 256 * 1024;
/// The largest file the store holds (an open file lives in RAM). Bigger ones are "big": listed, run and deleted only.
pub const FILESZ: usize = 64 * 1024 * 1024;
pub const PATHMAX: usize = 96;
const MAX_DEPTH: usize = 12;

type Res<T> = core::result::Result<T, FsError>;

pub struct Entry {
    /// Full path, no leading slash.
    pub name: String,
    pub is_dir: bool,
    /// File content (empty for directories and big files).
    pub data: Vec<u8>,
    pub big: bool,
    /// Real size of a big file.
    pub disksize: u64,
    pub mtime: u64,
    /// The disk refused the last write: the content exists only in RAM and `sync` tries again.
    pub unsaved: bool,
    /// The user has been warned about `unsaved`.
    told: bool,
    pub attr: u32,
    pub modified: Time,
}

impl Entry {
    pub fn size(&self) -> u64 { if self.big { self.disksize } else if self.is_dir { 0 } else { self.data.len() as u64 } }
    pub fn base(&self) -> &str { path::base_of(&self.name) }
    pub fn read_only(&self) -> bool { self.attr & ATTR_READ_ONLY != 0 }
}

/// Numbers of `chkdsk`.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Chkdsk { pub bytes: u64, pub files: usize, pub dirs: usize, pub free: usize, pub max_entries: usize, pub max_file: usize }

/// The time key of the version of `path` the disk still has (0 = none): what an `unsaved` entry's `mtime` holds, so that a
/// rescan can tell that old version from a file a program has written since.
fn on_disk(be: &mut dyn Backend, path: &str) -> u64 {
    let items = be.scan_dir(parent_name(path)).unwrap_or_default();
    items.iter().find(|i| path::eq_ci(&i.name, path::base_of(path))).map_or(0, |i| time_key(&i.modified))
}

pub struct Store {
    entries: Vec<Entry>,
    backend: Option<Box<dyn Backend>>,
    clock: Option<fn() -> Time>,
}

fn lower(s: &str) -> String { s.to_ascii_lowercase() }
fn join(dir: &str, name: &str) -> String { if dir.is_empty() { name.to_string() } else { alloc::format!("{}/{}", dir, name) } }
fn parent_name(rel: &str) -> &str { match rel.rfind('/') { Some(i) => &rel[..i], None => "" } }
/// `p` is `dir` or below it (case-insensitive); the root contains everything.
fn inside(p: &str, dir: &str) -> bool {
    dir.is_empty() || (p.len() >= dir.len() && p.is_char_boundary(dir.len()) && path::eq_ci(&p[..dir.len()], dir) && (p.len() == dir.len() || p.as_bytes()[dir.len()] == b'/'))
}

impl Store {
    pub const fn new() -> Store { Store { entries: Vec::new(), backend: None, clock: None } }

    /// Mirror to this disk from now on.
    pub fn set_backend(&mut self, b: Box<dyn Backend>) { self.backend = Some(b); }
    /// Where "now" comes from (stamped on files the kernel writes); default is "unknown".
    pub fn set_clock(&mut self, c: fn() -> Time) { self.clock = Some(c); }
    fn now(&self) -> Time { self.clock.map(|c| c()).unwrap_or_default() }

    pub fn entries(&self) -> &[Entry] { &self.entries }
    pub fn get(&self, i: usize) -> &Entry { &self.entries[i] }
    pub fn get_mut(&mut self, i: usize) -> &mut Entry { &mut self.entries[i] }

    // ------------------------------------------------------------ paths
    /// The user's `input` (relative to `cwd_abs`, "/" or "\" separated) as a store path with the case of the stored
    /// entries ("" = root); `None` when a component or the result is too long.
    pub fn resolve(&self, cwd_abs: &str, input: &str) -> Option<String> {
        let rel = self.resolve_raw(cwd_abs, input)?;
        Some(self.canonical(&rel))
    }
    /// Like `resolve`, keeping the case the user typed.
    pub fn resolve_raw(&self, cwd_abs: &str, input: &str) -> Option<String> {
        let abs = path::normalize(cwd_abs, input, PATHMAX + 1)?;
        Some(abs.trim_start_matches('/').to_string())
    }
    /// For a destination name: the directory part in the stored case, the last component as typed (so that a rename can
    /// change the letter case of a name).
    pub fn resolve_target(&self, cwd_abs: &str, input: &str) -> Option<String> {
        let raw = self.resolve_raw(cwd_abs, input)?;
        let base = path::base_of(&raw);
        Some(join(&self.canonical(parent_name(&raw)), base))
    }
    /// Rewrite every path prefix with the exact case of the stored entry.
    fn canonical(&self, rel: &str) -> String {
        let mut cur = String::new();
        for comp in rel.split('/').filter(|c| !c.is_empty()) {
            let cand = join(&cur, comp);
            cur = match self.find(&cand) { Some(i) => self.entries[i].name.clone(), None => cand };
        }
        cur
    }

    // ------------------------------------------------------------ lookup / create
    /// Index of the entry at `rel` (case-insensitive); the root is not an entry.
    pub fn find(&self, rel: &str) -> Option<usize> {
        if rel.is_empty() { return None; }
        self.entries.iter().position(|e| path::eq_ci(&e.name, rel))
    }
    pub fn is_dir_path(&self, rel: &str) -> bool { rel.is_empty() || self.find(rel).is_some_and(|i| self.entries[i].is_dir) }
    /// Indices of the entries directly inside directory `dir`, in table order.
    pub fn children(&self, dir: &str) -> Vec<usize> {
        (0..self.entries.len()).filter(|&i| parent_name(&self.entries[i].name) == dir).collect()
    }
    pub fn dir_empty(&self, dir: &str) -> bool { self.children(dir).is_empty() }

    /// A file or directory at `rel`; the existing one when the kind matches. Errors: parent missing (`NotFound`) or not a
    /// directory (`NotDir`), name too long, table full, a file where a directory is wanted (`Exists`) and vice versa (`IsDir`).
    pub fn create(&mut self, rel: &str, is_dir: bool) -> Res<usize> {
        if rel.is_empty() { return Err(FsError::Invalid); }
        if let Some(i) = self.find(rel) {
            return if self.entries[i].is_dir == is_dir { Ok(i) } else if is_dir { Err(FsError::Exists) } else { Err(FsError::IsDir) };
        }
        let base = path::base_of(rel);
        if base.is_empty() || rel.len() >= PATHMAX { return Err(FsError::TooLong); }
        let parent = parent_name(rel);
        if !parent.is_empty() {
            match self.find(parent) { None => return Err(FsError::NotFound), Some(p) if !self.entries[p].is_dir => return Err(FsError::NotDir), _ => {} }
        }
        if self.entries.len() >= MAXFILES {
            klog_warn!(Fac::Fs, "file table full ({} entries): cannot create /{}", MAXFILES, rel);
            return Err(FsError::NoSpace);
        }
        let attr = if is_dir { ATTR_DIRECTORY } else { ATTR_ARCHIVE };
        let modified = self.now();
        self.entries.push(Entry { name: rel.to_string(), is_dir, data: Vec::new(), big: false, disksize: 0, mtime: 0, unsaved: false, told: false, attr, modified });
        klog_debug!(Fac::Fs, "created {} /{}", if is_dir { "directory" } else { "file" }, rel);
        Ok(self.entries.len() - 1)
    }

    /// A disk-only entry for a file too big to load.
    pub fn create_big(&mut self, rel: &str, size: u64) -> Res<usize> {
        let i = self.create(rel, false)?;
        let e = &mut self.entries[i];
        e.data = Vec::new(); e.big = true; e.disksize = size;
        Ok(i)
    }

    /// Read a file that was left on the disk into RAM. Nothing to do for a loaded one; `NoSpace` above `FILESZ`.
    pub fn load_big(&mut self, i: usize) -> Res<()> {
        let e = &self.entries[i];
        if !e.big { return Ok(()); }
        if e.disksize > FILESZ as u64 { return Err(FsError::NoSpace); }
        let (name, size) = (e.name.clone(), e.disksize as usize);
        let Some(be) = self.backend.as_mut() else { return Err(FsError::Unsupported) };
        let Some(data) = be.read(&name, size).filter(|d| d.len() == size) else {
            klog_err!(Fac::Disk, "read of /{} failed ({} bytes)", name, size);
            return Err(FsError::Io);
        };
        let e = &mut self.entries[i];
        e.data = data; e.big = false; e.disksize = 0;
        Ok(())
    }

    /// A new directory, also on the disk. `Exists` when the name is taken.
    pub fn mkdir(&mut self, rel: &str) -> Res<usize> {
        if self.find(rel).is_some() { return Err(FsError::Exists); }
        let i = self.create(rel, true)?;
        self.mirror_mkdir(i);
        Ok(i)
    }

    /// Text appended to a file (what `fs_put` was). `NoSpace` when the file would pass the size limit.
    pub fn put(&mut self, i: usize, text: &str) -> Res<()> {
        let at = self.entries[i].data.len();
        self.write_at(i, at, text.as_bytes()).and_then(|n| if n == text.len() { Ok(()) } else { Err(FsError::NoSpace) })
    }

    /// Write `data` at `pos` (zero filled gap). Returns how many bytes fit under the file size limit.
    pub fn write_at(&mut self, i: usize, pos: usize, data: &[u8]) -> Res<usize> {
        if self.entries[i].is_dir { return Err(FsError::IsDir); }
        if self.entries[i].read_only() { return Err(FsError::Denied); }
        self.load_big(i)?;
        let e = &mut self.entries[i];
        let n = data.len().min(FILESZ.saturating_sub(pos));
        if n == 0 && !data.is_empty() { return Err(FsError::NoSpace); }
        if e.data.len() < pos + n { e.data.resize(pos + n, 0); }
        e.data[pos..pos + n].copy_from_slice(&data[..n]);
        Ok(n)
    }

    /// Truncate or zero-extend a file.
    pub fn set_len(&mut self, i: usize, len: usize) -> Res<()> {
        if self.entries[i].is_dir { return Err(FsError::IsDir); }
        if self.entries[i].read_only() { return Err(FsError::Denied); }
        if len > FILESZ { return Err(FsError::NoSpace); }
        if len == 0 { let e = &mut self.entries[i]; e.big = false; e.disksize = 0; }   // nothing to read first
        self.load_big(i)?;
        let e = &mut self.entries[i];
        e.data.resize(len, 0);
        Ok(())
    }

    // ------------------------------------------------------------ disk write-through
    /// Write a file to the disk; false when RAM only, big, or the write failed (the data stays in RAM).
    pub fn save(&mut self, i: usize) -> bool {
        let Some(be) = self.backend.as_mut() else { return false };
        let e = &mut self.entries[i];
        if e.big || e.is_dir { return false; }                         // never overwrite a big file with its empty stub
        e.told = false;                                                // a new write: warn again if it fails
        if be.save(&e.name, &e.data) {
            e.mtime = 1;
            e.unsaved = false;
            klog_debug!(Fac::Disk, "saved /{} ({} bytes)", e.name, e.data.len());
            true
        } else {
            klog_err!(Fac::Disk, "write of /{} failed ({} bytes): kept in RAM only", e.name, e.data.len());
            e.unsaved = true;
            e.mtime = on_disk(&mut **be, &e.name);
            false
        }
    }
    fn mirror_mkdir(&mut self, i: usize) -> bool {
        let Some(be) = self.backend.as_mut() else { return false };
        let name = self.entries[i].name.clone();
        self.entries[i].told = false;
        if be.mkdir(&name) { self.entries[i].mtime = 1; self.entries[i].unsaved = false; klog_debug!(Fac::Disk, "created directory /{}", name); true }
        else { self.entries[i].unsaved = true; klog_err!(Fac::Disk, "cannot create directory /{} on the disk", name); false }
    }
    /// Delete on the disk (a RAM-only entry may be missing there: that is only worth a warning when it was known to be on it).
    fn mirror_delete(&mut self, name: &str, known_on_disk: bool) {
        let Some(be) = self.backend.as_mut() else { return };
        if be.delete(name) { klog_debug!(Fac::Disk, "deleted /{}", name); }
        else if known_on_disk { klog_warn!(Fac::Disk, "cannot delete /{}: not on the disk", name); }
    }

    // ------------------------------------------------------------ write-back
    /// Put queued writes on the disk and try again what could not be written before.
    pub fn sync(&mut self) {
        let Some(be) = self.backend.as_mut() else { return };
        for e in self.entries.iter_mut().filter(|e| e.unsaved) {        // table order: directories before their files
            if if e.is_dir { be.mkdir(&e.name) } else { be.save(&e.name, &e.data) } { e.mtime = 1; e.unsaved = false; }
        }
        self.flush_queue();
    }
    /// Put queued writes on the disk, without retrying (a rescan must not overwrite what a program has just written).
    fn flush_queue(&mut self) {
        let Some(be) = self.backend.as_mut() else { return };
        let failed: Vec<(String, u64)> = be.flush().into_iter().map(|p| { let old = on_disk(&mut **be, &p); (p, old) }).collect();
        for (path, old) in failed {
            if let Some(i) = self.find(&path) { self.entries[i].mtime = old; self.entries[i].unsaved = true; }
        }
    }
    /// Paths that exist only in RAM because the disk refused them.
    pub fn unsaved(&self) -> Vec<String> { self.entries.iter().filter(|e| e.unsaved).map(|e| e.name.clone()).collect() }
    /// The unsaved paths nobody has been warned about yet; they count as told from now on.
    pub fn take_new_unsaved(&mut self) -> Vec<String> {
        self.entries.iter_mut().filter(|e| e.unsaved && !e.told).map(|e| { e.told = true; e.name.clone() }).collect()
    }
    pub fn set_write_back(&mut self, on: bool) { if let Some(be) = self.backend.as_mut() { be.set_deferred(on); } }

    // ------------------------------------------------------------ delete
    /// Delete a file or an EMPTY directory, on the disk too (only entries that exist on the disk are deleted there).
    pub fn remove(&mut self, i: usize) {
        let e = self.entries.remove(i);
        self.mirror_delete(&e.name, e.mtime != 0);
    }
    /// Delete an empty directory.
    pub fn rmdir(&mut self, i: usize) -> Res<()> {
        if !self.entries[i].is_dir { return Err(FsError::NotDir); }
        if !self.dir_empty(&self.entries[i].name) { return Err(FsError::NotEmpty); }
        self.remove(i);
        Ok(())
    }

    // ------------------------------------------------------------ copy / move
    /// Copy a file or a whole directory tree. A directory into itself fails; an existing destination FILE is only
    /// replaced when `overwrite` is set (existing destination directories are merged into). Big files cannot be copied.
    pub fn copy(&mut self, src: &str, dst: &str, overwrite: bool) -> Res<()> { self.tree_op(src, dst, false, overwrite, 0) }
    /// Move (copy, then delete the source). Same rules as `copy`; a change of letter case only is a rename in place.
    pub fn move_(&mut self, src: &str, dst: &str, overwrite: bool) -> Res<()> { self.tree_op(src, dst, true, overwrite, 0) }

    fn tree_op(&mut self, src: &str, dst: &str, mv: bool, overwrite: bool, depth: usize) -> Res<()> {
        let si = self.find(src).ok_or(FsError::NotFound)?;
        if depth >= MAX_DEPTH { return Err(FsError::TooLong); }
        if src == dst { return Err(FsError::Invalid); }
        self.load_big(si)?;                                                           // directories are never big
        if self.find(dst) == Some(si) { return self.rename_case(si, dst); }       // only the letter case changes
        if !self.entries[si].is_dir { return self.copy_file(si, dst, mv, overwrite); }
        if inside(dst, src) { return Err(FsError::Invalid); }                       // a directory into itself
        let di = self.create(dst, true)?;
        if self.entries[di].mtime == 0 { self.mirror_mkdir(di); }
        let kids: Vec<String> = self.children(src).into_iter().map(|k| self.entries[k].name.clone()).collect();
        let mut first_err = None;
        for k in kids {
            let child = join(dst, path::base_of(&k));
            if let Err(e) = self.tree_op(&k, &child, mv, overwrite, depth + 1) { first_err.get_or_insert(e); }
        }
        if mv && first_err.is_none() { if let Some(sd) = self.find(src) { self.remove(sd); } }
        first_err.map_or(Ok(()), Err)
    }

    fn rename_case(&mut self, i: usize, dst: &str) -> Res<()> {
        if self.entries[i].is_dir { return Err(FsError::Unsupported); }
        let old = self.entries[i].name.clone();
        self.mirror_delete(&old, true);                                                    // FAT keeps one name per case: delete, rewrite
        self.entries[i].name = dst.to_string();
        if self.save(i) { Ok(()) } else { Err(FsError::Io) }
    }

    fn copy_file(&mut self, si: usize, dst: &str, mv: bool, overwrite: bool) -> Res<()> {
        let di = match self.find(dst) {
            Some(d) if self.entries[d].is_dir => return Err(FsError::IsDir),
            Some(_) if !overwrite => return Err(FsError::Exists),
            Some(d) if self.entries[d].read_only() => return Err(FsError::Denied),
            Some(d) => d,
            None => self.create(dst, false)?,
        };
        let data = self.entries[si].data.clone();
        { let e = &mut self.entries[di]; e.data = data; e.big = false; e.disksize = 0; }
        if !self.save(di) && self.backend.is_some() { return Err(FsError::Io); }
        if mv {
            self.flush_queue();                                        // the source goes only once the copy is on the disk
            if self.entries[di].unsaved { return Err(FsError::Io); }
            if let Some(s) = self.find(&self.entries[si].name.clone()) { self.remove(s); }
        }
        Ok(())
    }

    // ------------------------------------------------------------ numbers
    pub fn chkdsk(&self) -> Chkdsk {
        let (mut files, mut dirs, mut bytes) = (0, 0, 0);
        for e in &self.entries { if e.is_dir { dirs += 1 } else { files += 1; bytes += e.size() } }
        Chkdsk { bytes, files, dirs, free: MAXFILES - files - dirs, max_entries: MAXFILES, max_file: FILESZ }
    }

    // ------------------------------------------------------------ the disk mirror: load and rescan
    /// Entries that exist on the disk (mtime != 0).
    fn disk_backed(&self) -> bool { self.entries.iter().any(|e| e.mtime != 0) }

    /// Read the volume into the store (boot). Returns the number of files read.
    pub fn load(&mut self) -> usize {
        if let Some(be) = self.backend.as_mut() { be.recover(); }
        self.scan().0
    }

    /// Resync with the disk after programs wrote through UEFI. Returns (files read or updated, entries forgotten).
    pub fn rescan(&mut self) -> (usize, usize) {
        let (n, gone) = self.scan();
        if n > 0 || gone > 0 { klog_info!(Fac::Disk, "rescan: {} files read or updated, {} gone", n, gone); }
        else { klog_debug!(Fac::Disk, "rescan: no changes"); }
        (n, gone)
    }

    fn scan(&mut self) -> (usize, usize) {
        self.flush_queue();                                // the disk must have our writes before it is believed
        let Some(mut be) = self.backend.take() else { return (0, 0) };
        let mut seen = BTreeSet::new();
        let mut n = 0;
        self.walk(&mut *be, "", 0, &mut seen, &mut n);
        self.backend = Some(be);
        let mut gone = 0;
        if seen.is_empty() {
            if self.disk_backed() { klog_warn!(Fac::Disk, "rescan found nothing on the volume: keeping the file store as it is"); }
        } else {
            self.entries.retain(|e| {
                let keep = e.mtime == 0 || seen.contains(&lower(&e.name));
                if !keep { klog_debug!(Fac::Disk, "forgot /{} (gone from the disk)", e.name); gone += 1; }
                keep
            });
        }
        (n, gone)
    }

    /// Mark every disk-backed entry below `dir` as seen (its listing failed: assume it is unchanged).
    fn keep_subtree(&self, dir: &str, seen: &mut BTreeSet<String>) {
        for e in &self.entries { if e.mtime != 0 && !e.name.is_empty() && (dir.is_empty() || (inside(&e.name, dir) && e.name.len() > dir.len())) { seen.insert(lower(&e.name)); } }
    }

    fn walk(&mut self, be: &mut dyn Backend, dir: &str, depth: usize, seen: &mut BTreeSet<String>, n: &mut usize) {
        let Some(items) = be.scan_dir(dir) else {
            klog_warn!(Fac::Disk, "cannot read directory /{}: keeping what the store has", dir);
            self.keep_subtree(dir, seen);
            return;
        };
        if dir.is_empty() && items.is_empty() { self.keep_subtree("", seen); return; }          // an empty root listing is a failed read
        for it in items { self.visit(be, dir, depth, &it, seen, n); }
    }

    /// One directory entry found on the disk: add, reload or leave alone, and recurse into directories.
    fn visit(&mut self, be: &mut dyn Backend, dir: &str, depth: usize, it: &DirItem, seen: &mut BTreeSet<String>, n: &mut usize) {
        if it.name.len() >= PATHMAX - 6 || !it.name.is_ascii() { return; }
        if depth == 0 && it.name.eq_ignore_ascii_case("EFI") { return; }                         // the firmware's own directory
        let p = join(dir, &it.name);
        if p.len() >= PATHMAX { return; }
        let key = time_key(&it.modified);
        let big = !it.is_dir && it.size > LOAD_MAX as u64;
        let mut old = self.find(&p);
        if let Some(o) = old {
            let e = &self.entries[o];
            if e.unsaved && !it.is_dir && e.mtime == key { seen.insert(lower(&e.name)); return; }   // the old version: ours is newer
        }
        if let Some(o) = old {                                                                   // a file became a directory, or crossed the size limit
            if self.entries[o].is_dir != it.is_dir || (!it.is_dir && self.entries[o].big != big) { self.entries.remove(o); old = None; }
        }
        if let Some(o) = old {
            seen.insert(lower(&self.entries[o].name));
            if !it.is_dir && self.entries[o].mtime == key && self.entries[o].size() == it.size { return; }   // unchanged
        }
        let Ok(i) = (if big { self.create_big(&p, it.size) } else { self.create(&p, it.is_dir) }) else { return };
        seen.insert(lower(&self.entries[i].name));
        { let e = &mut self.entries[i]; e.attr = it.attr; e.modified = it.modified; }
        if it.is_dir {
            self.entries[i].mtime = 1;
            self.entries[i].unsaved = false;
            if depth < MAX_DEPTH { self.walk(be, &p, depth + 1, seen, n); }
        } else if big {
            self.entries[i].mtime = key;
            self.entries[i].unsaved = false;
            klog_debug!(Fac::Disk, "listed big file /{} ({} bytes, not loaded)", p, it.size);
        } else {
            match be.read(&p, it.size as usize) {
                Some(d) => {
                    klog_debug!(Fac::Disk, "{} /{} ({} bytes)", if old.is_some() { "reloaded" } else { "loaded" }, p, d.len());
                    let e = &mut self.entries[i]; e.data = d; e.mtime = key; e.unsaved = false; *n += 1;
                }
                None => {
                    klog_err!(Fac::Disk, "read of /{} failed", p);
                    if old.is_none() { self.entries.remove(i); seen.remove(&lower(&p)); }          // never keep a half-loaded new file
                }
            }
        }
    }

    // ------------------------------------------------------------ seed
    /// The standard directories of the layout (`LAYOUT_DIRS`): missing ones are created in RAM and on the disk.
    pub fn ensure_layout(&mut self) {
        for d in LAYOUT_DIRS { if self.find(d).is_none() { let _ = self.mkdir(d); } }
    }

    /// The sample files (/root/hello.rs, fib.rs, ..., demo.bat); a file the user already has wins.
    pub fn seed(&mut self) {
        self.ensure_layout();
        for (base, text) in seed::FILES {
            let name = alloc::format!("{}/{}", seed::HOME, base);
            let name = name.as_str();
            if self.find(name).is_some() { continue; }
            if let Ok(i) = self.create(name, false) { let _ = self.put(i, text); self.save(i); }
        }
    }
}

impl Default for Store { fn default() -> Self { Store::new() } }

// ================================================================ the kernel's global store
/// The kernel's file store. Owner: this module; commands reach it through `StoreFs`.
pub static STORE: Global<Store> = Global::new(Store::new());

/// A `Fs` on the global store that follows the shell session's current directory (`dos::cwd`).
pub fn fs() -> StoreFs { StoreFs::new() }

/// After a rescan the current directory may be gone: back to the root.
fn fix_cwd(store: &Global<Store>) {
    let cwd = crate::dos::cwd();
    if cwd != "/" && !store.with(|s| s.is_dir_path(cwd.trim_start_matches('/'))) { crate::dos::set_cwd("/"); }
}

/// Boot step "load the volume": mirror the boot volume into the store and log the census.
pub fn load() {
    #[cfg(target_os = "uefi")]
    {
        let t0 = crate::platform::ms64();
        if !crate::disk::root().is_null() { STORE.with(|s| s.set_backend(Box::new(cache::Cache::new(crate::disk::VolBackend(crate::disk::FwVolume))))); }
        STORE.with(|s| s.load());
        let c = STORE.with(|s| s.chkdsk());
        klog_info!(Fac::Disk, "volume loaded: {} files, {} directories in {} ms", c.files, c.dirs, crate::platform::ms64() - t0);
    }
}

/// `disk_rescan`: resync the store with the disk (after every program, and for the service).
pub fn rescan() { STORE.with(|s| s.rescan()); fix_cwd(&STORE); }

/// Write queued file data to the disk (see `cache`).
pub fn sync() { STORE.with(|s| s.sync()); }
/// Paths the disk refused (after a `sync`).
pub fn unsaved() -> Vec<String> { STORE.with(|s| s.unsaved()) }

/// What to tell the user about `paths` that are in memory only; `None` when there are none.
pub fn warning(paths: &[String]) -> Option<String> {
    if paths.is_empty() { return None; }
    let mut t = String::from("warning: not written to the disk, kept in memory only:\n");
    for p in paths.iter().take(5) { t.push_str(&alloc::format!("  /{}\n", p)); }
    if paths.len() > 5 { t.push_str(&alloc::format!("  and {} more\n", paths.len() - 5)); }
    t.push_str("Free some space and run sync, or they are lost at reboot.\n");
    Some(t)
}
/// The warning for failures not yet reported (the shell prints it after a command).
pub fn new_warning() -> Option<String> { warning(&STORE.with(|s| s.take_new_unsaved())) }

/// Boot: write-back from here on, unless nova.ini says `cache=writethrough`.
pub fn apply_cache_setting(ini: &str) {
    let through = crate::ini::get(ini, "cache").is_some_and(|v| v.trim().eq_ignore_ascii_case("writethrough"));
    STORE.with(|s| s.set_write_back(!through));
    klog_info!(Fac::Disk, "file cache: {}", if through { "write-through" } else { "write-back" });
}

fn c_sync(cx: &mut crate::cmd::Cx, _: &str) {
    sync();
    STORE.with(|s| s.take_new_unsaved());                       // told here, not again after the command
    if let Some(t) = warning(&unsaved()) { cx.io.write_str(&t); cx.status = 1; }
}
/// Register the `sync` command (boot step).
pub fn register_command() {
    use crate::cmd::{self, Command};
    cmd::register_all("core", &[Command { name: "sync", group: Some("Files"), usage: "sync", help: "write cached file data to the disk", run: c_sync }]);
}

/// Create the standard directories (/bin /etc /root /tmp /usr /var/log ...) the first time; boot, before anything writes to them.
pub fn ensure_layout() { STORE.with(|s| s.ensure_layout()); }

/// Seed the sample files (boot, after the log file is up like the C kernel).
pub fn seed() { STORE.with(|s| s.seed()); }

/// nova.ini as text ("" when missing).
pub fn read_ini() -> String {
    STORE.with(|s| s.find(crate::logfile::INI).map(|i| String::from_utf8_lossy(&s.get(i).data).into_owned()).unwrap_or_default())
}
/// Replace nova.ini (RAM and disk).
pub fn write_ini(text: &str) -> bool {
    STORE.with(|s| {
        let Ok(i) = s.create(crate::logfile::INI, false) else { return false };
        s.get_mut(i).data = text.as_bytes().to_vec();
        s.save(i)
    })
}

/// Numbers for `chkdsk`.
pub fn chkdsk() -> Chkdsk { STORE.with(|s| s.chkdsk()) }

#[cfg(test)]
mod tests;
