//! `StoreFs`: `nova_fs::Fs` on the RAM store. This is the `Cx::fs` the DOS layer works with.
//!
//! Paths are the `Fs` kind ("/a/b" or relative to the current directory, '/' or '\' separators, case-insensitive). Files
//! are edited in RAM; the disk copy is written when a file that changed is closed (and when `StoreFs` is dropped), so a
//! command that writes many small pieces does one disk write. Directories and deletes go through at once.
use super::{Store, FILESZ};
use crate::global::Global;
use alloc::string::String;
use alloc::vec::Vec;
use nova_fs::{DirEntry, Fd, Fs, FsError, OpenMode, Result, Stat, Time};

struct OpenFile { name: String, pos: usize, writable: bool, dirty: bool }

pub struct StoreFs {
    pub(super) store: &'static Global<Store>,
    /// `None`: follow the shell session's directory (`dos::cwd`); `Some`: a fixed one (tests, other users).
    cwd: Option<String>,
    open: Vec<Option<OpenFile>>,
}

impl Default for StoreFs { fn default() -> Self { StoreFs::new() } }

impl StoreFs {
    /// On the kernel's global store, following the shell's current directory.
    pub fn new() -> StoreFs { StoreFs { store: &super::STORE, cwd: None, open: Vec::new() } }
    /// On another store with a fixed current directory (host tests).
    pub fn on(store: &'static Global<Store>, cwd: &str) -> StoreFs { StoreFs { store, cwd: Some(String::from(cwd)), open: Vec::new() } }

    fn cwd_now(&self) -> String { self.cwd.clone().unwrap_or_else(crate::dos::cwd) }

    /// Store path of a user path (canonical case), or `TooLong`.
    fn rel(&self, p: &str) -> Result<String> {
        let cwd = self.cwd_now();
        self.store.with(|s| s.resolve(&cwd, p)).ok_or(FsError::TooLong)
    }

    fn file(&mut self, fd: Fd) -> Result<&mut OpenFile> { self.open.get_mut(fd).and_then(|f| f.as_mut()).ok_or(FsError::Invalid) }

    /// Write the disk copy of a changed file.
    fn flush_file(store: &Global<Store>, f: &OpenFile) {
        if !f.dirty { return; }
        store.with(|s| if let Some(i) = s.find(&f.name) { s.save(i); });
    }
}

impl Drop for StoreFs {
    fn drop(&mut self) {
        for f in self.open.drain(..).flatten() { Self::flush_file(self.store, &f); }
    }
}

fn dir_entry(e: &super::Entry) -> DirEntry { DirEntry { name: String::from(e.base()), is_dir: e.is_dir, size: e.size(), attr: e.attr, modified: e.modified } }

impl Fs for StoreFs {
    fn replaces_safely(&self) -> bool { true }                   // `VolBackend::save` does it
    fn cwd(&self) -> String { self.cwd_now() }

    fn stat(&mut self, p: &str) -> Result<Stat> {
        let rel = self.rel(p)?;
        self.store.with(|s| {
            if rel.is_empty() { return Ok(Stat { is_dir: true, size: 0, modified: Time::default() }); }
            let e = s.get(s.find(&rel).ok_or(FsError::NotFound)?);
            Ok(Stat { is_dir: e.is_dir, size: e.size(), modified: e.modified })
        })
    }

    fn list(&mut self, p: &str, max: usize) -> Result<Vec<DirEntry>> {
        let rel = self.rel(p)?;
        self.store.with(|s| {
            if !rel.is_empty() {
                let e = s.get(s.find(&rel).ok_or(FsError::NotFound)?);
                if !e.is_dir { return Err(FsError::NotDir); }
            }
            Ok(s.children(&rel).into_iter().take(max).map(|i| dir_entry(s.get(i))).collect())
        })
    }

    fn open(&mut self, p: &str, mode: OpenMode) -> Result<Fd> {
        let rel = self.rel(p)?;
        if rel.is_empty() { return Err(FsError::IsDir); }
        let (name, dirty) = self.store.with(|s| -> Result<(String, bool)> {
            match s.find(&rel) {
                Some(i) => {
                    if s.get(i).is_dir { return Err(FsError::IsDir); }
                    match mode {
                        OpenMode::CreateNew => Err(FsError::Exists),
                        // above FILESZ a file cannot be loaded: it opens for reading (empty) but not for writing
                        OpenMode::Read => { let _ = s.load_big(i); Ok((s.get(i).name.clone(), false)) }
                        OpenMode::Create => Ok((s.get(i).name.clone(), false)),
                        OpenMode::Write => if s.get(i).read_only() { Err(FsError::Denied) } else { s.load_big(i)?; Ok((s.get(i).name.clone(), false)) },
                        OpenMode::Truncate => { s.set_len(i, 0)?; Ok((s.get(i).name.clone(), true)) }
                    }
                }
                None => {
                    if matches!(mode, OpenMode::Read | OpenMode::Write) { return Err(FsError::NotFound); }
                    let i = s.create(&rel, false)?;
                    Ok((s.get(i).name.clone(), true))                     // a new file reaches the disk even if nothing is written
                }
            }
        })?;
        let f = OpenFile { name, pos: 0, writable: mode != OpenMode::Read, dirty };
        match self.open.iter().position(|o| o.is_none()) {
            Some(slot) => { self.open[slot] = Some(f); Ok(slot) }
            None => { self.open.push(Some(f)); Ok(self.open.len() - 1) }
        }
    }

    fn read(&mut self, fd: Fd, buf: &mut [u8]) -> Result<usize> {
        let (name, pos) = { let f = self.file(fd)?; (f.name.clone(), f.pos) };
        let n = self.store.with(|s| -> Result<usize> {
            let e = s.get(s.find(&name).ok_or(FsError::NotFound)?);
            let n = e.data.len().saturating_sub(pos).min(buf.len());
            buf[..n].copy_from_slice(&e.data[pos..pos + n]);
            Ok(n)
        })?;
        self.file(fd)?.pos += n;
        Ok(n)
    }

    fn write(&mut self, fd: Fd, buf: &[u8]) -> Result<usize> {
        let (name, pos, writable) = { let f = self.file(fd)?; (f.name.clone(), f.pos, f.writable) };
        if !writable { return Err(FsError::Denied); }
        let n = self.store.with(|s| { let i = s.find(&name).ok_or(FsError::NotFound)?; s.write_at(i, pos, buf) })?;
        let f = self.file(fd)?;
        f.pos += n;
        f.dirty = true;
        Ok(n)
    }

    fn set_len(&mut self, fd: Fd, len: u64) -> Result<()> {
        let (name, writable) = { let f = self.file(fd)?; (f.name.clone(), f.writable) };
        if !writable { return Err(FsError::Denied); }
        if len > FILESZ as u64 { return Err(FsError::NoSpace); }
        self.store.with(|s| { let i = s.find(&name).ok_or(FsError::NotFound)?; s.set_len(i, len as usize) })?;
        let f = self.file(fd)?;
        f.pos = f.pos.min(len as usize);
        f.dirty = true;
        Ok(())
    }

    fn close(&mut self, fd: Fd) -> Result<()> {
        let f = self.open.get_mut(fd).and_then(|f| f.take()).ok_or(FsError::Invalid)?;
        Self::flush_file(self.store, &f);
        Ok(())
    }

    fn remove_file(&mut self, p: &str) -> Result<()> {
        let rel = self.rel(p)?;
        self.store.with(|s| {
            let i = s.find(&rel).ok_or(FsError::NotFound)?;
            if s.get(i).is_dir { return Err(FsError::IsDir); }
            if s.get(i).read_only() { return Err(FsError::Denied); }
            s.remove(i);
            Ok(())
        })
    }

    fn remove_dir(&mut self, p: &str) -> Result<()> {
        let rel = self.rel(p)?;
        if rel.is_empty() { return Err(FsError::Invalid); }
        self.store.with(|s| { let i = s.find(&rel).ok_or(FsError::NotFound)?; s.rmdir(i) })
    }

    fn create_dir(&mut self, p: &str) -> Result<()> {
        let rel = self.rel(p)?;
        if rel.is_empty() { return Err(FsError::Exists); }
        self.store.with(|s| s.mkdir(&rel).map(|_| ()))
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        let a = self.rel(from)?;
        let cwd = self.cwd_now();
        let b = self.store.with(|s| s.resolve_target(&cwd, to)).ok_or(FsError::TooLong)?;
        if a.is_empty() || b.is_empty() { return Err(FsError::Invalid); }
        self.store.with(|s| {
            let si = s.find(&a).ok_or(FsError::NotFound)?;
            if s.find(&b).is_some_and(|d| d != si) { return Err(FsError::Exists); }   // never overwrites
            s.move_(&a, &b, false)
        })
    }

    fn rescan(&mut self) {
        self.store.with(|s| s.rescan());
        if self.cwd.is_none() { super::fix_cwd(self.store); }
    }
}
