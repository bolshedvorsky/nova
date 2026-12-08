//! The file API Nova programs in Rust use, as traits, so the same program logic runs on the firmware (`nova-rt::fs`) and
//! on the Mac against real temp directories (`std_fs::StdFs`, feature `std`, used by the host tests).
//!
//! Paths are `/`-separated strings, absolute ("/bin/edit.efi") or relative to the program's current directory.
//! Names are case-insensitive, like the FAT volume Nova lives on.
#![cfg_attr(not(feature = "std"), no_std)]
extern crate alloc;

pub mod args;
pub mod path;
#[cfg(feature = "std")]
pub mod std_fs;

use alloc::string::String;
use alloc::vec::Vec;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FsError { NotFound, Exists, NotEmpty, NotDir, IsDir, Denied, NoSpace, Invalid, TooLong, Io, Unsupported }
pub type Result<T> = core::result::Result<T, FsError>;

/// A timestamp as the firmware reports it (no time zone handling).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Time { pub year: u16, pub month: u8, pub day: u8, pub hour: u8, pub min: u8, pub sec: u8 }

/// EFI_FILE attribute bits (also used by the host implementation).
pub const ATTR_READ_ONLY: u32 = 0x01;
pub const ATTR_HIDDEN: u32 = 0x02;
pub const ATTR_SYSTEM: u32 = 0x04;
pub const ATTR_DIRECTORY: u32 = 0x10;
pub const ATTR_ARCHIVE: u32 = 0x20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirEntry { pub name: String, pub is_dir: bool, pub size: u64, pub attr: u32, pub modified: Time }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stat { pub is_dir: bool, pub size: u64, pub modified: Time }

/// How `Fs::open` treats the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenMode {
    /// existing file, read only
    Read,
    /// existing file, read and write, content kept
    Write,
    /// created empty when missing, content kept otherwise (like O_CREAT)
    Create,
    /// must not exist yet (like O_CREAT|O_EXCL): never overwrites
    CreateNew,
    /// created, or emptied when it exists (like O_TRUNC)
    Truncate,
}

pub type Fd = usize;

pub trait Fs {
    /// The current directory ("/" when unknown).
    fn cwd(&self) -> String;
    fn stat(&mut self, path: &str) -> Result<Stat>;
    /// The entries of a directory without "." and "..", at most `max` of them, in disk order. Always starts at the
    /// first entry (a fresh directory handle: UEFI handles keep their read position).
    fn list(&mut self, path: &str, max: usize) -> Result<Vec<DirEntry>>;
    fn open(&mut self, path: &str, mode: OpenMode) -> Result<Fd>;
    fn read(&mut self, fd: Fd, buf: &mut [u8]) -> Result<usize>;
    fn write(&mut self, fd: Fd, buf: &[u8]) -> Result<usize>;
    /// Truncate or extend the open file to `len` bytes.
    fn set_len(&mut self, fd: Fd, len: u64) -> Result<()>;
    fn close(&mut self, fd: Fd) -> Result<()>;
    fn remove_file(&mut self, path: &str) -> Result<()>;
    /// Remove an EMPTY directory (`NotEmpty` otherwise).
    fn remove_dir(&mut self, path: &str) -> Result<()>;
    fn create_dir(&mut self, path: &str) -> Result<()>;
    /// Rename or move (the destination must not exist). May be `Unsupported` for directories on some firmware.
    fn rename(&mut self, from: &str, to: &str) -> Result<()>;
    /// Tell the kernel files changed behind its back (services `disk_rescan`). Called after changes.
    fn rescan(&mut self) {}
    /// True when replacing a file's content never loses the old version on a failure by itself (the kernel's store).
    fn replaces_safely(&self) -> bool { false }
}

/// Starting other programs (through the Nova services protocol on the real system).
pub trait Spawn {
    /// Run a program (a path, or a name looked up on PATH) with arguments (argv[0] is added), wait, return its exit status.
    fn spawn(&mut self, program: &str, args: &[&str], cwd: &str) -> Result<i32>;
    /// Run a shell command line (`run prog.c`, batch files...) in `cwd`; returns its exit status.
    fn command(&mut self, line: &str, cwd: &str) -> Result<i32>;
}

/// Read up to `max` bytes of a file.
pub fn read_file<F: Fs + ?Sized>(fs: &mut F, path: &str, max: usize) -> Result<Vec<u8>> {
    let fd = fs.open(path, OpenMode::Read)?;
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    while out.len() < max {
        let want = (max - out.len()).min(buf.len());
        match fs.read(fd, &mut buf[..want]) {
            Ok(0) => break,
            Ok(n) => out.extend_from_slice(&buf[..n]),
            Err(e) => { let _ = fs.close(fd); return Err(e); }
        }
    }
    fs.close(fd)?;
    Ok(out)
}

/// What is appended to a file's name for the new content while it replaces the old one. The kernel finishes or discards
/// such a file at boot, after a save that was interrupted.
pub const SAVING: &str = ".nova~";

/// A file being written so that a failure never loses what was there. An existing file is replaced only by `commit`,
/// from a copy written beside it; a new file that is not committed is removed again.
pub struct Replace { target: String, writing: String, created: bool }

impl Replace {
    /// Start writing `path`: what to write to, and its open file.
    pub fn begin<F: Fs + ?Sized>(fs: &mut F, path: &str) -> Result<(Replace, Fd)> {
        let old = fs.stat(path);
        if matches!(old, Ok(s) if s.is_dir) { return Err(FsError::IsDir); }
        let created = old.is_err();
        if created || fs.replaces_safely() {
            let fd = fs.open(path, OpenMode::Truncate)?;
            return Ok((Replace { target: String::from(path), writing: String::from(path), created }, fd));
        }
        let fd = fs.open(path, OpenMode::Write)?;                     // a read-only file stays refused
        fs.close(fd)?;
        let target = stored_case(fs, path);
        let beside = alloc::format!("{}{}", target, SAVING);
        let (writing, fd) = match fs.open(&beside, OpenMode::Truncate) {
            Ok(fd) => (beside, fd),
            Err(FsError::TooLong) | Err(FsError::Invalid) => (target.clone(), fs.open(&target, OpenMode::Truncate)?),   // no room in the name
            Err(e) => return Err(e),
        };
        Ok((Replace { target, writing, created }, fd))
    }

    /// Everything is written: put the new content in place.
    pub fn commit<F: Fs + ?Sized>(self, fs: &mut F, fd: Fd) -> Result<()> {
        if let Err(e) = fs.close(fd) { self.discard(fs); return Err(e); }
        if self.writing == self.target { return Ok(()); }
        if let Err(e) = fs.remove_file(&self.target) { self.discard(fs); return Err(e); }
        fs.rename(&self.writing, &self.target)
    }

    /// Writing failed: leave things as they were.
    pub fn abort<F: Fs + ?Sized>(self, fs: &mut F, fd: Fd) {
        let _ = fs.close(fd);
        self.discard(fs);
    }

    fn discard<F: Fs + ?Sized>(&self, fs: &mut F) {
        if self.created || self.writing != self.target { let _ = fs.remove_file(&self.writing); }
    }
}

/// All of `data` to an open file.
pub fn write_all<F: Fs + ?Sized>(fs: &mut F, fd: Fd, mut data: &[u8]) -> Result<()> {
    while !data.is_empty() {
        match fs.write(fd, data)? { 0 => return Err(FsError::NoSpace), n => data = &data[n..] }
    }
    Ok(())
}

/// Write a whole file (created or replaced, see `Replace`).
pub fn write_file<F: Fs + ?Sized>(fs: &mut F, path: &str, data: &[u8]) -> Result<()> {
    let (r, fd) = Replace::begin(fs, path)?;
    match write_all(fs, fd, data) {
        Ok(()) => r.commit(fs, fd),
        Err(e) => { r.abort(fs, fd); Err(e) }
    }
}

/// `path` with its last component in the letter case the directory has it, so that saving does not rename.
fn stored_case<F: Fs + ?Sized>(fs: &mut F, path: &str) -> String {
    let (head, name) = path.split_at(path.rfind('/').map_or(0, |i| i + 1));
    let dir = match head { "" => fs.cwd(), "/" => String::from("/"), h => String::from(&h[..h.len() - 1]) };
    let found = fs.list(&dir, usize::MAX).ok().and_then(|l| l.into_iter().find(|e| e.name.eq_ignore_ascii_case(name)));
    match found { Some(e) => alloc::format!("{}{}", head, e.name), None => String::from(path) }
}

