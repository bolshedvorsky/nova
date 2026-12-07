//! Files, directories and program start for Nova programs, straight on the firmware (`UefiFs`: the Simple File System
//! protocol of the boot volume) and the Nova services protocol (`UefiSpawn`). Both implement the `nova-fs` traits, so
//! program logic is written once and tested on the host.
//!
//! Wire format: backslash paths in UCS-2 relative to the volume root ("a\b"; the root is "\"). The API is '/'-separated and
//! resolves relative paths against the program's current directory. Rules that bite (CLAUDE.md): a directory handle keeps
//! its read position, so every listing opens a fresh handle; a directory cannot be opened for writing.
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::ptr::null_mut;
use nova_fs::{path, DirEntry, Fd, Fs, FsError, OpenMode, Result, Spawn, Stat, Time, ATTR_DIRECTORY};
use nova_sys::*;

const PATH_MAX: usize = 260;

fn map_status(s: Status) -> FsError {
    match s {
        WARN_DELETE_FAILURE | ACCESS_DENIED | WRITE_PROTECTED => FsError::Denied,
        NOT_FOUND => FsError::NotFound,
        VOLUME_FULL => FsError::NoSpace,
        INVALID_PARAMETER => FsError::Invalid,
        UNSUPPORTED => FsError::Unsupported,
        _ => FsError::Io,
    }
}

/// "/a/b" -> UCS-2 "a\b" + NUL ("\" for the root).
fn wire_path(abs: &str) -> Result<Vec<u16>> {
    let mut w: Vec<u16> = Vec::new();
    for c in abs.trim_start_matches('/').chars() {
        if c == '/' { w.push(b'\\' as u16); } else { let mut b = [0u16; 2]; w.extend_from_slice(c.encode_utf16(&mut b)); }
    }
    if w.is_empty() { w.push(b'\\' as u16); }
    if w.len() >= PATH_MAX { return Err(FsError::TooLong); }
    w.push(0);
    Ok(w)
}

fn name_of(w: &[u16]) -> String {
    char::decode_utf16(w.iter().copied().take_while(|&u| u != 0)).map(|r| r.unwrap_or('?')).collect()
}

/// Raw EFI_FILE_INFO bytes (8-byte aligned storage).
struct Info(Vec<u64>);
impl Info {
    fn header(&self) -> &FileInfoHeader { unsafe { &*(self.0.as_ptr() as *const FileInfoHeader) } }
    fn is_dir(&self) -> bool { self.header().attribute & FILE_DIRECTORY != 0 }
    fn time(&self) -> Time {
        let t = &self.header().modify;
        Time { year: t.year, month: t.month, day: t.day, hour: t.hour, min: t.minute, sec: t.second }
    }
    fn name(&self) -> String {
        let n = (self.0.len() * 8 - FILE_INFO_NAME_OFFSET) / 2;
        let w = unsafe { core::slice::from_raw_parts((self.0.as_ptr() as *const u8).add(FILE_INFO_NAME_OFFSET) as *const u16, n) };
        name_of(w)
    }
}

pub struct UefiFs {
    root: *mut FileProtocol,
    cwd: String,
    open: Vec<Option<*mut FileProtocol>>,
}

impl Default for UefiFs { fn default() -> Self { UefiFs::new() } }

impl UefiFs {
    pub fn new() -> UefiFs { UefiFs { root: null_mut(), cwd: crate::cwd(), open: Vec::new() } }

    fn volume(&mut self) -> Result<*mut FileProtocol> {
        if self.root.is_null() {
            let mut sfs: *mut c_void = null_mut();
            let mut root: *mut FileProtocol = null_mut();
            unsafe {
                if (crate::boot().locate_protocol)(&SIMPLE_FS_GUID, null_mut(), &mut sfs) != SUCCESS || sfs.is_null() { return Err(FsError::Io); }
                let sfs = sfs as *mut SimpleFileSystem;
                if ((*sfs).open_volume)(sfs, &mut root) != SUCCESS || root.is_null() { return Err(FsError::Io); }
            }
            self.root = root;
        }
        Ok(self.root)
    }

    fn abs(&self, p: &str) -> String { path::resolve(&self.cwd, p) }

    /// A fresh handle on `p` (never reuse a directory handle: it keeps its read position).
    fn open_handle(&mut self, p: &str, mode: u64, attrs: u64) -> Result<*mut FileProtocol> {
        let root = self.volume()?;
        let w = wire_path(&self.abs(p))?;
        let mut h: *mut FileProtocol = null_mut();
        let s = unsafe { ((*root).open)(root, &mut h, w.as_ptr(), mode, attrs) };
        if s != SUCCESS || h.is_null() { return Err(map_status(s)); }
        Ok(h)
    }

    fn info_of(h: *mut FileProtocol) -> Result<Info> {
        let mut buf = vec![0u64; 128];                     // 1 KB, grown when the name is longer
        loop {
            let mut size = buf.len() * 8;
            let s = unsafe { ((*h).get_info)(h, &FILE_INFO_GUID, &mut size, buf.as_mut_ptr() as *mut u8) };
            if s == SUCCESS { return Ok(Info(buf)); }
            if s == BUFFER_TOO_SMALL && size > buf.len() * 8 { buf = vec![0u64; size.div_ceil(8)]; continue; }
            return Err(map_status(s));
        }
    }

    fn close_handle(h: *mut FileProtocol) { unsafe { ((*h).close)(h); } }

    /// Is `p` a directory? (opens, asks, closes)
    fn is_dir(&mut self, p: &str) -> Result<bool> {
        let h = self.open_handle(p, FILE_MODE_READ, 0)?;
        let r = Self::info_of(h).map(|i| i.is_dir());
        Self::close_handle(h);
        r
    }

    /// Read the next directory entry of an open directory handle (None at the end).
    fn next_entry(h: *mut FileProtocol) -> Result<Option<Info>> {
        let mut buf = vec![0u64; 128];
        loop {
            let mut size = buf.len() * 8;
            let s = unsafe { ((*h).read)(h, &mut size, buf.as_mut_ptr() as *mut u8) };
            if s == BUFFER_TOO_SMALL && size > buf.len() * 8 { buf = vec![0u64; size.div_ceil(8)]; continue; }
            if s != SUCCESS { return Err(map_status(s)); }
            return Ok(if size == 0 { None } else { Some(Info(buf)) });
        }
    }

    fn file_handle(&self, fd: Fd) -> Result<*mut FileProtocol> { self.open.get(fd).copied().flatten().ok_or(FsError::Invalid) }

    fn register(&mut self, h: *mut FileProtocol) -> Fd {
        if let Some(i) = self.open.iter().position(|f| f.is_none()) { self.open[i] = Some(h); i } else { self.open.push(Some(h)); self.open.len() - 1 }
    }

    /// Open for writing; a directory (which the firmware refuses with "access denied") is reported as `IsDir`.
    fn open_rw(&mut self, p: &str, extra: u64, attrs: u64) -> Result<*mut FileProtocol> {
        match self.open_handle(p, FILE_MODE_READ | FILE_MODE_WRITE | extra, attrs) {
            Err(FsError::Denied) if extra == 0 => Err(if self.is_dir(p) == Ok(true) { FsError::IsDir } else { FsError::Denied }),
            r => r,
        }
    }

    fn truncate_handle(h: *mut FileProtocol, len: u64) -> Result<()> {
        let mut info = Self::info_of(h)?;
        let old = info.header().file_size;
        if old == len { return Ok(()); }
        let mut pos = 0u64;
        unsafe { ((*h).get_position)(h, &mut pos); }
        unsafe { (*(info.0.as_mut_ptr() as *mut FileInfoHeader)).file_size = len; }
        let size = info.header().size as usize;
        let s = unsafe { ((*h).set_info)(h, &FILE_INFO_GUID, size, info.0.as_ptr() as *const u8) };
        let mut res = if s == SUCCESS { Ok(()) } else { Err(map_status(s)) };
        if res.is_err() && len > old {                    // firmware without size changes in SetInfo: extend by writing zeros
            res = Self::extend_with_zeros(h, len - old);
        }
        unsafe { ((*h).set_position)(h, pos.min(len)); }
        res
    }

    fn extend_with_zeros(h: *mut FileProtocol, mut left: u64) -> Result<()> {
        let zeros = [0u8; 512];
        unsafe { ((*h).set_position)(h, u64::MAX); }
        while left > 0 {
            let mut n = (left as usize).min(zeros.len());
            if unsafe { ((*h).write)(h, &mut n, zeros.as_ptr()) } != SUCCESS || n == 0 { return Err(FsError::NoSpace); }
            left -= n as u64;
        }
        Ok(())
    }

    fn delete_handle(h: *mut FileProtocol) -> Result<()> {
        // Delete closes the handle in every case; WARN_DELETE_FAILURE means the file was not deleted
        let s = unsafe { ((*h).delete)(h) };
        if s == SUCCESS { Ok(()) } else { Err(FsError::Denied) }
    }
}

impl Fs for UefiFs {
    fn cwd(&self) -> String { self.cwd.clone() }

    fn stat(&mut self, p: &str) -> Result<Stat> {
        let h = self.open_handle(p, FILE_MODE_READ, 0)?;
        let r = Self::info_of(h).map(|i| Stat { is_dir: i.is_dir(), size: if i.is_dir() { 0 } else { i.header().file_size }, modified: i.time() });
        Self::close_handle(h);
        r
    }

    fn list(&mut self, p: &str, max: usize) -> Result<Vec<DirEntry>> {
        let h = self.open_handle(p, FILE_MODE_READ, 0)?;                 // a fresh handle: starts at the first entry
        let mut out = Vec::new();
        let result = (|| {
            if !Self::info_of(h)?.is_dir() { return Err(FsError::NotDir); }
            while out.len() < max {
                let Some(e) = Self::next_entry(h)? else { break };
                let name = e.name();
                if name == "." || name == ".." { continue; }
                let hd = e.header();
                out.push(DirEntry { name, is_dir: e.is_dir(), size: if e.is_dir() { 0 } else { hd.file_size },
                                    attr: hd.attribute as u32, modified: e.time() });
            }
            Ok(())
        })();
        Self::close_handle(h);
        result.map(|_| out)
    }

    fn open(&mut self, p: &str, mode: OpenMode) -> Result<Fd> {
        let h = match mode {
            OpenMode::Read => {
                let h = self.open_handle(p, FILE_MODE_READ, 0)?;
                if Self::info_of(h).map(|i| i.is_dir()).unwrap_or(false) { Self::close_handle(h); return Err(FsError::IsDir); }
                h
            }
            OpenMode::Write => self.open_rw(p, 0, 0)?,
            OpenMode::Create => match self.open_rw(p, 0, 0) {
                Err(FsError::NotFound) => self.open_rw(p, FILE_MODE_CREATE, 0)?,
                r => r?,
            },
            OpenMode::CreateNew => {
                if let Ok(h) = self.open_handle(p, FILE_MODE_READ, 0) { Self::close_handle(h); return Err(FsError::Exists); }
                self.open_rw(p, FILE_MODE_CREATE, 0)?
            }
            OpenMode::Truncate => match self.open_rw(p, 0, 0) {
                Err(FsError::NotFound) => self.open_rw(p, FILE_MODE_CREATE, 0)?,
                Ok(h) => {
                    if Self::truncate_handle(h, 0).is_err() {         // cannot shrink: delete and create afresh
                        Self::delete_handle(h)?;
                        self.open_rw(p, FILE_MODE_CREATE, 0)?
                    } else { h }
                }
                Err(e) => return Err(e),
            },
        };
        Ok(self.register(h))
    }

    fn read(&mut self, fd: Fd, buf: &mut [u8]) -> Result<usize> {
        let h = self.file_handle(fd)?;
        let mut n = buf.len();
        let s = unsafe { ((*h).read)(h, &mut n, buf.as_mut_ptr()) };
        if s != SUCCESS { return Err(FsError::Io); }
        crate::svc::acct(0, n as u64);
        Ok(n)
    }

    fn write(&mut self, fd: Fd, buf: &[u8]) -> Result<usize> {
        let h = self.file_handle(fd)?;
        let mut n = buf.len();
        let s = unsafe { ((*h).write)(h, &mut n, buf.as_ptr()) };
        if s != SUCCESS { return Err(map_status(s)); }
        if n == 0 && !buf.is_empty() { return Err(FsError::NoSpace); }
        crate::svc::acct(1, n as u64);
        Ok(n)
    }

    fn set_len(&mut self, fd: Fd, len: u64) -> Result<()> { Self::truncate_handle(self.file_handle(fd)?, len) }

    fn close(&mut self, fd: Fd) -> Result<()> {
        let h = self.file_handle(fd)?;
        self.open[fd] = None;
        let s = unsafe { ((*h).flush)(h) };
        Self::close_handle(h);
        // a handle opened for reading refuses the flush: not a failure
        if s != SUCCESS && map_status(s) != FsError::Denied { return Err(map_status(s)); }
        Ok(())
    }

    fn remove_file(&mut self, p: &str) -> Result<()> {
        let h = self.open_rw(p, 0, 0)?;
        if Self::info_of(h).map(|i| i.is_dir()).unwrap_or(false) { Self::close_handle(h); return Err(FsError::IsDir); }
        Self::delete_handle(h)
    }

    fn remove_dir(&mut self, p: &str) -> Result<()> {
        // a directory cannot be opened for writing in EDK2's FAT driver? It can: only files refuse it. Try writable first.
        let h = match self.open_handle(p, FILE_MODE_READ | FILE_MODE_WRITE, 0) {
            Ok(h) => h,
            Err(FsError::Denied) => return Err(FsError::Denied),
            Err(e) => return Err(e),
        };
        if !Self::info_of(h)?.is_dir() { Self::close_handle(h); return Err(FsError::NotDir); }
        loop {
            match Self::next_entry(h) {
                Ok(Some(e)) => { let n = e.name(); if n == "." || n == ".." { continue; } Self::close_handle(h); return Err(FsError::NotEmpty); }
                Ok(None) => break,
                Err(e) => { Self::close_handle(h); return Err(e); }
            }
        }
        Self::delete_handle(h)
    }

    fn create_dir(&mut self, p: &str) -> Result<()> {
        if let Ok(h) = self.open_handle(p, FILE_MODE_READ, 0) { Self::close_handle(h); return Err(FsError::Exists); }
        let parent = path::parent_of(&self.abs(p));
        if !self.is_dir(&parent)? { return Err(FsError::NotDir); }
        let h = self.open_handle(p, FILE_MODE_READ | FILE_MODE_WRITE | FILE_MODE_CREATE, FILE_DIRECTORY)?;
        Self::close_handle(h);
        Ok(())
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        // the new name is the absolute path from the volume root; the firmware moves the entry
        let h = self.open_handle(from, FILE_MODE_READ | FILE_MODE_WRITE, 0)?;
        let r = (|| {
            let mut info = Self::info_of(h)?;
            let wire = wire_path(&self.abs(to))?;                    // "a\b" + NUL (or "\" + NUL for the root)
            let mut name: Vec<u16> = vec![b'\\' as u16];
            if !(wire.len() == 2 && wire[0] == b'\\' as u16) { name.extend_from_slice(&wire[..wire.len() - 1]); }
            name.push(0);
            let total = FILE_INFO_NAME_OFFSET + name.len() * 2;
            if total > info.0.len() * 8 { info.0.resize(total.div_ceil(8), 0); }
            unsafe {
                (*(info.0.as_mut_ptr() as *mut FileInfoHeader)).size = total as u64;
                core::ptr::copy_nonoverlapping(name.as_ptr() as *const u8, (info.0.as_mut_ptr() as *mut u8).add(FILE_INFO_NAME_OFFSET), name.len() * 2);
            }
            let s = unsafe { ((*h).set_info)(h, &FILE_INFO_GUID, total, info.0.as_ptr() as *const u8) };
            if s == SUCCESS { Ok(()) } else { Err(map_status(s)) }
        })();
        Self::close_handle(h);
        r
    }

    /// Files changed behind the kernel's back: let it reload its RAM store.
    fn rescan(&mut self) {
        if let Some(s) = crate::services() { unsafe { (s.disk_rescan)(); } }
    }
}

impl Drop for UefiFs {
    fn drop(&mut self) {
        for h in self.open.drain(..).flatten() { Self::close_handle(h); }
        if !self.root.is_null() { Self::close_handle(self.root); }
    }
}

// ---------------------------------------------------------------- starting programs
fn cstr(s: &str) -> Vec<u8> { let mut v = Vec::from(s.as_bytes()); v.push(0); v }

/// `Spawn` through the Nova services protocol (services.h `spawn` and `run_command`).
pub struct UefiSpawn { fs: UefiFs }

impl Default for UefiSpawn { fn default() -> Self { UefiSpawn::new() } }

impl UefiSpawn {
    pub fn new() -> UefiSpawn { UefiSpawn { fs: UefiFs::new() } }

    /// A program name without a directory is searched on PATH (default "/bin:/"); ".efi" is optional.
    fn find(&mut self, program: &str) -> Result<String> {
        if program.is_empty() { return Err(FsError::NotFound); }
        let direct = program.contains('/') || program.contains('\\');
        let mut dirs: Vec<String> = Vec::new();
        if direct { dirs.push(String::new()); } else {
            let mut buf = [0u8; 256];
            let n = crate::services().map(|s| unsafe { (s.shell_getenv)(b"PATH\0".as_ptr(), buf.as_mut_ptr(), buf.len() as u64) }).unwrap_or(-1);
            let list = if n > 0 { String::from_utf8_lossy(&buf[..(n as usize).min(buf.len() - 1)]).into_owned() } else { String::from("/bin:/") };
            for d in list.split(|c| c == ':' || c == ';') { dirs.push(String::from(if d.is_empty() { "." } else { d })); }
        }
        for d in dirs {
            let cand = if direct { String::from(program) } else { path::join(&d, program) };
            for c in [cand.clone(), alloc::format!("{}.efi", cand)] {
                if let Ok(st) = self.fs.stat(&c) { if !st.is_dir { return Ok(path::resolve(&self.fs.cwd, &c)); } }
            }
        }
        Err(FsError::NotFound)
    }
}

impl Spawn for UefiSpawn {
    fn spawn(&mut self, program: &str, args: &[&str], cwd: &str) -> Result<i32> {
        let svc = crate::services().ok_or(FsError::Unsupported)?;
        let abs = self.find(program)?;
        let mut cmd = String::from(program);
        for a in args {
            cmd.push(' ');
            if a.contains(' ') { cmd.push('"'); cmd.push_str(a); cmd.push('"'); } else { cmd.push_str(a); }
        }
        let (p, c, d) = (cstr(&abs), cstr(&cmd), cstr(cwd));
        let mut status = 0u64;
        let rc = unsafe { (svc.spawn)(p.as_ptr(), c.as_ptr(), d.as_ptr(), core::ptr::null(), null_mut(), 0, null_mut(), &mut status) };
        self.fs.rescan();
        match rc { 0 => Ok(status as i32), -2 => Err(FsError::NotFound), _ => Err(FsError::Invalid) }
    }

    fn command(&mut self, line: &str, cwd: &str) -> Result<i32> {
        let svc = crate::services().ok_or(FsError::Unsupported)?;
        let (l, d) = (cstr(line), cstr(cwd));
        let rc = unsafe { (svc.run_command)(l.as_ptr(), d.as_ptr(), core::ptr::null(), core::ptr::null(), 0, null_mut(), 0, null_mut()) };
        self.fs.rescan();
        Ok(rc)
    }
}

#[allow(dead_code)]
const _: u64 = ATTR_DIRECTORY as u64;
