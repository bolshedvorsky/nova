//! `Fs` on the host's real file system (feature `std`, for tests). A virtual `/`-rooted tree is mapped below a real
//! directory, and names are matched case-insensitively like the FAT volume, whatever the host does (APFS may or may not).
use crate::{path, DirEntry, Fd, Fs, FsError, OpenMode, Result, Stat, Time, ATTR_ARCHIVE, ATTR_DIRECTORY};
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

pub struct StdFs {
    root: PathBuf,
    cwd: String,
    files: Vec<Option<fs::File>>,
    /// Refuse to rename directories (a FAT firmware without directory renames): forces copy + delete.
    pub no_dir_rename: bool,
    /// Number of `rescan` calls (tests check that changes are announced to the kernel).
    pub rescans: usize,
    /// A full disk: files can be created, writing to them fails.
    pub full: bool,
}

impl StdFs {
    /// `root` is the real directory that is "/" for the program; `cwd` the virtual current directory.
    pub fn new(root: &Path, cwd: &str) -> StdFs {
        StdFs { root: root.to_path_buf(), cwd: cwd.to_string(), files: Vec::new(), no_dir_rename: false, rescans: 0, full: false }
    }

    /// Real path of a virtual one: every existing component is matched case-insensitively, missing ones are kept as typed.
    fn real(&self, vpath: &str) -> PathBuf {
        let abs = path::resolve(&self.cwd, vpath);
        let mut cur = self.root.clone();
        for comp in abs.split('/').filter(|c| !c.is_empty()) {
            let mut found = None;
            if let Ok(rd) = fs::read_dir(&cur) {
                for e in rd.flatten() {
                    let n = e.file_name().to_string_lossy().into_owned();
                    if path::eq_ci(&n, comp) { let exact = n == comp; found = Some(n); if exact { break; } }
                }
            }
            cur.push(found.as_deref().unwrap_or(comp));
        }
        cur
    }
}

fn err(e: std::io::Error) -> FsError {
    use std::io::ErrorKind::*;
    match e.kind() {
        NotFound => FsError::NotFound,
        AlreadyExists => FsError::Exists,
        DirectoryNotEmpty => FsError::NotEmpty,
        NotADirectory => FsError::NotDir,
        IsADirectory => FsError::IsDir,
        PermissionDenied => FsError::Denied,
        StorageFull => FsError::NoSpace,
        InvalidInput => FsError::Invalid,
        _ => FsError::Io,
    }
}

/// Seconds since 1970 -> calendar time (proleptic Gregorian, UTC).
fn time_of(m: &fs::Metadata) -> Time {
    let secs = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
    let days = (secs / 86400) as i64;
    let rem = secs % 86400;
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    let year = (yoe + era * 400 + if month <= 2 { 1 } else { 0 }) as u16;
    Time { year, month, day, hour: (rem / 3600) as u8, min: (rem % 3600 / 60) as u8, sec: (rem % 60) as u8 }
}

impl Fs for StdFs {
    fn cwd(&self) -> String { self.cwd.clone() }

    fn stat(&mut self, p: &str) -> Result<Stat> {
        let m = fs::metadata(self.real(p)).map_err(err)?;
        Ok(Stat { is_dir: m.is_dir(), size: if m.is_dir() { 0 } else { m.len() }, modified: time_of(&m) })
    }

    fn list(&mut self, p: &str, max: usize) -> Result<Vec<DirEntry>> {
        let mut out = Vec::new();
        for e in fs::read_dir(self.real(p)).map_err(err)?.flatten() {
            if out.len() >= max { break; }
            let m = match e.metadata() { Ok(m) => m, Err(_) => continue };
            let is_dir = m.is_dir();
            out.push(DirEntry { name: e.file_name().to_string_lossy().into_owned(), is_dir, size: if is_dir { 0 } else { m.len() },
                                attr: if is_dir { ATTR_DIRECTORY } else { ATTR_ARCHIVE }, modified: time_of(&m) });
        }
        Ok(out)
    }

    fn open(&mut self, p: &str, mode: OpenMode) -> Result<Fd> {
        let real = self.real(p);
        if real.is_dir() { return Err(FsError::IsDir); }
        let mut o = fs::OpenOptions::new();
        match mode {
            OpenMode::Read => o.read(true),
            OpenMode::Write => o.read(true).write(true),
            OpenMode::Create => o.read(true).write(true).create(true),
            OpenMode::CreateNew => o.read(true).write(true).create_new(true),
            OpenMode::Truncate => o.read(true).write(true).create(true).truncate(true),
        };
        let f = o.open(real).map_err(err)?;
        self.files.push(Some(f));
        Ok(self.files.len() - 1)
    }

    fn read(&mut self, fd: Fd, buf: &mut [u8]) -> Result<usize> {
        self.files.get_mut(fd).and_then(|f| f.as_mut()).ok_or(FsError::Invalid)?.read(buf).map_err(err)
    }
    fn write(&mut self, fd: Fd, buf: &[u8]) -> Result<usize> {
        if self.full && !buf.is_empty() { return Err(FsError::NoSpace); }
        self.files.get_mut(fd).and_then(|f| f.as_mut()).ok_or(FsError::Invalid)?.write(buf).map_err(err)
    }
    fn set_len(&mut self, fd: Fd, len: u64) -> Result<()> {
        let f = self.files.get_mut(fd).and_then(|f| f.as_mut()).ok_or(FsError::Invalid)?;
        let pos = f.stream_position().map_err(err)?;
        f.set_len(len).map_err(err)?;
        f.seek(SeekFrom::Start(pos.min(len))).map_err(err)?;
        Ok(())
    }
    fn close(&mut self, fd: Fd) -> Result<()> {
        match self.files.get_mut(fd).and_then(|f| f.take()) { Some(_) => Ok(()), None => Err(FsError::Invalid) }
    }

    fn remove_file(&mut self, p: &str) -> Result<()> {
        let real = self.real(p);
        if real.is_dir() { return Err(FsError::IsDir); }
        fs::remove_file(real).map_err(err)
    }
    fn remove_dir(&mut self, p: &str) -> Result<()> { fs::remove_dir(self.real(p)).map_err(err) }
    fn create_dir(&mut self, p: &str) -> Result<()> { fs::create_dir(self.real(p)).map_err(err) }

    fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        let (a, b) = (self.real(from), self.real(to));
        if self.no_dir_rename && a.is_dir() { return Err(FsError::Unsupported); }
        if !a.exists() { return Err(FsError::NotFound); }
        if b.exists() { return Err(FsError::Exists); }      // FAT: one name per letter case, never overwrites
        fs::rename(a, b).map_err(err)
    }

    fn rescan(&mut self) { self.rescans += 1; }
}
