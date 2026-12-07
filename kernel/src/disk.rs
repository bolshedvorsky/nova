//! The boot volume: the firmware file protocol (EFI_SIMPLE_FILE_SYSTEM) and the disk mirror logic of the RAM store
//! (port of src/kernel/disk.c). OWNER: the phase-5 store agent.
//!
//! Layers, so that everything except the firmware calls is host tested (`cargo test -p nova-kernel`):
//! * `RawVolume` / `RawHandle`: the UEFI file protocol as traits. The firmware implements them (`fw`, UEFI only), the host
//!   tests implement a fake that behaves like firmware: a directory handle keeps its read position, only a new `open` or
//!   `set_position(0)` starts at the first entry, subdirectories list "." and "..", paths are UCS-2 with backslashes.
//! * `VolBackend<V>`: the `store::Backend` on top of a `RawVolume`: write-through (save, mkdir, delete) and the directory
//!   scans behind `load` and `rescan`. EVERY scan opens a fresh directory handle and also calls `set_position(0)`.
//! * `fw` (UEFI only): opening the boot volume, `FwVolume: RawVolume`, `FirmwareVolume: logfile::Volume` for the log sink.
//!
//! Rules that bite (CLAUDE.md): a directory handle keeps its read position (open a fresh one per listing); paths on the
//! wire are UCS-2 with backslashes, relative to the root.
use crate::klog::Fac;
use crate::klog_warn;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use nova_fs::{Time, SAVING};

/// How the store opens something on the volume.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OpenKind { Read, ReadWrite, CreateFile, CreateDir }

/// One directory entry as the firmware reports it (EFI_FILE_INFO).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawEntry { pub name: String, pub is_dir: bool, pub size: u64, pub modified: Time, pub attr: u32 }

/// An open firmware handle (closed on drop).
pub trait RawHandle {
    /// Next directory entry (including "." and ".." in subdirectories); `None` at the end of the directory or on an error.
    fn next_entry(&mut self) -> Option<RawEntry>;
    fn set_position(&mut self, pos: u64);
    /// Read up to `size` bytes from the current position.
    fn read_all(&mut self, size: usize) -> Option<Vec<u8>>;
    /// All bytes written or false.
    fn write_all(&mut self, data: &[u8]) -> bool;
    /// Delete the file or empty directory (consumes the handle).
    fn delete(self: Box<Self>) -> bool;
    /// Give the file the path `to` ("a/b", same directory; nothing may be there).
    fn rename(self: Box<Self>, to: &str) -> bool;
}

/// The volume root, as the file protocol's `Open`. `path` is "a/b" (no leading slash), "" is the root.
pub trait RawVolume {
    fn open(&mut self, path: &str, kind: OpenKind) -> Option<Box<dyn RawHandle>>;
}

/// A listed directory entry for the store (without "." / "..").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirItem { pub name: String, pub is_dir: bool, pub size: u64, pub modified: Time, pub attr: u32 }

/// Fingerprint of a modification time (not a real timestamp), used to notice files changed behind the kernel's back.
/// Always >= 2: 0 means "RAM only" and 1 "written by the kernel, time unknown" in the store.
pub fn time_key(t: &Time) -> u64 {
    ((((((t.year as u64 * 13 + t.month as u64) * 32 + t.day as u64) * 24 + t.hour as u64) * 60 + t.min as u64) * 60) + t.sec as u64) + 2
}

/// What the RAM store needs from the disk.
pub trait Backend {
    /// Write a whole file (replacing it).
    fn save(&mut self, path: &str, data: &[u8]) -> bool;
    fn mkdir(&mut self, path: &str) -> bool;
    /// Delete a file or an empty directory.
    fn delete(&mut self, path: &str) -> bool;
    /// The entries of a directory read with a FRESH handle; `None` when it cannot be read (a failed or empty enumeration:
    /// a real subdirectory always lists "." and ".."). The root may be empty.
    fn scan_dir(&mut self, path: &str) -> Option<Vec<DirItem>>;
    /// The content of a file (`size` bytes expected).
    fn read(&mut self, path: &str, size: usize) -> Option<Vec<u8>>;
    /// Put queued writes on the disk; returns the paths that could not be written (`store::cache`).
    fn flush(&mut self) -> Vec<String> { Vec::new() }
    /// Turn write-back on or off.
    fn set_deferred(&mut self, _on: bool) {}
    /// Boot only (nothing may be saving): finish or discard the saves that were interrupted.
    fn recover(&mut self) {}
}

/// `Backend` over a `RawVolume`.
pub struct VolBackend<V: RawVolume>(pub V);

impl<V: RawVolume> VolBackend<V> {
    /// A new file with this content, or no file: a truncated one would be loaded as if it were the real thing.
    fn create(&mut self, path: &str, data: &[u8]) -> bool {
        let Some(mut h) = self.0.open(path, OpenKind::CreateFile) else { return false };
        if h.write_all(data) { return true; }
        h.delete();
        false
    }

    /// A `*.nova~` file without its original was complete (the original goes only after it): it takes the name. Beside
    /// its original it may be half written: it is dropped.
    fn recover_dir(&mut self, dir: &str, depth: usize) {
        let Some(items) = self.scan_dir(dir) else { return };
        for it in &items {
            let join = |n: &str| if dir.is_empty() { String::from(n) } else { alloc::format!("{}/{}", dir, n) };
            if it.is_dir {
                if depth < 12 && !(depth == 0 && it.name.eq_ignore_ascii_case("EFI")) { self.recover_dir(&join(&it.name), depth + 1); }
                continue;
            }
            let Some(base) = it.name.strip_suffix(SAVING) else { continue };
            let new = join(&it.name);
            if items.iter().any(|o| o.name.eq_ignore_ascii_case(base)) {
                if self.delete(&new) { klog_warn!(Fac::Disk, "dropped /{}: an interrupted save, the old file is kept", new); }
            } else if self.0.open(&new, OpenKind::ReadWrite).is_some_and(|h| h.rename(&join(base))) {
                klog_warn!(Fac::Disk, "recovered /{} from an interrupted save", join(base));
            }
        }
    }
}

impl<V: RawVolume> Backend for VolBackend<V> {
    /// An existing file is replaced only once the new content is complete beside it (`nova_fs::SAVING`).
    fn save(&mut self, path: &str, data: &[u8]) -> bool {
        if self.0.open(path, OpenKind::ReadWrite).is_none() { return self.create(path, data); }
        let new = alloc::format!("{}{}", path, SAVING);
        if let Some(h) = self.0.open(&new, OpenKind::ReadWrite) { h.delete(); }
        if !self.create(&new, data) { return false; }                        // the old version is untouched
        if !self.delete(path) { self.delete(&new); return false; }
        self.0.open(&new, OpenKind::ReadWrite).is_some_and(|h| h.rename(path))
    }
    fn recover(&mut self) { self.recover_dir("", 0); }
    fn mkdir(&mut self, path: &str) -> bool { self.0.open(path, OpenKind::CreateDir).is_some() }
    fn delete(&mut self, path: &str) -> bool {
        match self.0.open(path, OpenKind::ReadWrite) { Some(h) => h.delete(), None => false }
    }
    fn scan_dir(&mut self, path: &str) -> Option<Vec<DirItem>> {
        let mut h = self.0.open(path, OpenKind::Read)?;      // a fresh handle: it starts at entry 0 ...
        h.set_position(0);                                   // ... and we make sure, whatever the firmware does
        let mut raw = 0usize;
        let mut out = Vec::new();
        while let Some(e) = h.next_entry() {
            raw += 1;
            if e.name == "." || e.name == ".." { continue; }
            out.push(DirItem { name: e.name, is_dir: e.is_dir, size: e.size, modified: e.modified, attr: e.attr });
        }
        if raw == 0 && !path.is_empty() { return None; }     // nothing, not even "." and "..": the read failed
        Some(out)
    }
    fn read(&mut self, path: &str, size: usize) -> Option<Vec<u8>> {
        let mut h = self.0.open(path, OpenKind::Read)?;
        let d = h.read_all(size)?;
        nova_kbase::acct::add(nova_kbase::acct::Kind::DiskRead, d.len() as u64);
        Some(d)
    }
}

#[cfg(target_os = "uefi")]
pub use fw::*;

#[cfg(target_os = "uefi")]
mod fw {
use crate::global::Global;
use super::{OpenKind, RawEntry, RawHandle, RawVolume};
use nova_fs::Time;
use crate::klog::Fac;
use crate::logfile::{Mode, VolFile, Volume};
use crate::{klog_debug, klog_err};
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::ptr::null_mut;
use nova_sys::*;

struct Root(*mut FileProtocol);
static ROOT: Global<Root> = Global::new(Root(null_mut()));

pub fn root() -> *mut FileProtocol { ROOT.with(|r| r.0) }

/// Open the volume the kernel was loaded from. False (logged) when there is no usable disk.
pub fn init(image: Handle) -> bool {
    let bs = nova_rt::boot_services();
    ROOT.with(|r| r.0 = null_mut());
    let mut li: *mut c_void = null_mut();
    let mut sfs: *mut c_void = null_mut();
    let mut root: *mut FileProtocol = null_mut();
    // SAFETY: the standard protocol chain image -> device handle -> Simple File System -> OpenVolume.
    unsafe {
        if (bs.handle_protocol)(image, &LOADED_IMAGE_GUID, &mut li) != SUCCESS { klog_err!(Fac::Disk, "boot image has no loaded-image protocol: no disk"); return false; }
        let dev = (*(li as *mut LoadedImage)).device_handle;
        if (bs.handle_protocol)(dev, &SIMPLE_FS_GUID, &mut sfs) != SUCCESS { klog_err!(Fac::Disk, "boot device has no file system protocol: no disk"); return false; }
        let sfs = sfs as *mut SimpleFileSystem;
        if ((*sfs).open_volume)(sfs, &mut root) != SUCCESS || root.is_null() { klog_err!(Fac::Disk, "cannot open the boot volume: no disk"); return false; }
    }
    klog_debug!(Fac::Disk, "boot volume opened");
    ROOT.with(|r| r.0 = root);
    true
}

/// "a/b" -> UCS-2 "a\b" + NUL.
fn widen(name: &str) -> Vec<u16> {
    let mut w: Vec<u16> = name.trim_start_matches('/').chars().flat_map(|c| { let c = if c == '/' { '\\' } else { c }; let mut b = [0u16; 2]; let n = c.encode_utf16(&mut b).len(); b.into_iter().take(n).collect::<Vec<_>>() }).collect();
    if w.is_empty() { w.push(b'\\' as u16); }
    w.push(0);
    w
}

fn open_raw(name: &str, mode: u64) -> Option<*mut FileProtocol> {
    let r = root();
    if r.is_null() { return None; }
    let mut h: *mut FileProtocol = null_mut();
    let w = widen(name);
    // SAFETY: Open on the root directory handle with a NUL terminated wide path.
    let s = unsafe { ((*r).open)(r, &mut h, w.as_ptr(), mode, 0) };
    if s == SUCCESS && !h.is_null() { Some(h) } else { None }
}

/// An open firmware file; closed on drop.
pub struct FwFile(*mut FileProtocol);
impl Drop for FwFile { fn drop(&mut self) { unsafe { ((*self.0).close)(self.0); } } }
impl VolFile for FwFile {
    fn read(&mut self, buf: &mut [u8]) -> Option<usize> {
        let mut n = buf.len();
        if unsafe { ((*self.0).read)(self.0, &mut n, buf.as_mut_ptr()) } == SUCCESS { nova_kbase::acct::add(nova_kbase::acct::Kind::DiskRead, n as u64); Some(n) } else { None }
    }
    fn write(&mut self, data: &[u8]) -> bool {
        let mut n = data.len();
        let ok = unsafe { ((*self.0).write)(self.0, &mut n, data.as_ptr()) == SUCCESS && n == data.len() };
        nova_kbase::acct::add(nova_kbase::acct::Kind::DiskWrite, n as u64);
        ok
    }
    fn seek_end(&mut self) { unsafe { ((*self.0).set_position)(self.0, u64::MAX); } }
    fn delete(self: Box<Self>) {
        let h = self.0;
        core::mem::forget(self);                       // Delete closes the handle itself
        unsafe { ((*h).delete)(h); }
    }
}

/// The boot volume for `logfile`.
pub struct FirmwareVolume;
impl Volume for FirmwareVolume {
    fn available(&self) -> bool { !root().is_null() }
    fn open(&self, name: &str, mode: Mode) -> Option<Box<dyn VolFile>> {
        let m = match mode { Mode::Read => FILE_MODE_READ, Mode::ReadWrite => FILE_MODE_READ | FILE_MODE_WRITE, Mode::Create => FILE_MODE_READ | FILE_MODE_WRITE | FILE_MODE_CREATE };
        open_raw(name, m).map(|h| Box::new(FwFile(h)) as Box<dyn VolFile>)
    }
}

/// EFI_FILE_INFO of an open handle (8-byte aligned storage; grown when the name is long).
fn info_of(h: *mut FileProtocol) -> Option<Vec<u64>> {
    let mut buf = vec![0u64; 128];
    loop {
        let mut size = buf.len() * 8;
        let s = unsafe { ((*h).get_info)(h, &FILE_INFO_GUID, &mut size, buf.as_mut_ptr() as *mut u8) };
        if s == SUCCESS { return Some(buf); }
        if s == BUFFER_TOO_SMALL && size > buf.len() * 8 { buf = vec![0u64; size.div_ceil(8)]; continue; }
        return None;
    }
}
fn header(b: &[u64]) -> &FileInfoHeader { unsafe { &*(b.as_ptr() as *const FileInfoHeader) } }

/// (is a directory, size) of a path.
pub fn stat(path: &str) -> Option<(bool, u64)> {
    let h = FwFile(open_raw(path, FILE_MODE_READ)?);
    let i = info_of(h.0)?;
    Some((header(&i).attribute & FILE_DIRECTORY != 0, header(&i).file_size))
}
pub fn is_file(path: &str) -> bool { stat(path).is_some_and(|(d, _)| !d) }

/// The whole file, or the firmware status.
pub fn read_file(path: &str) -> Result<Vec<u8>, Status> {
    let h = FwFile(open_raw(path, FILE_MODE_READ).ok_or(NOT_FOUND)?);
    let size = info_of(h.0).map(|i| header(&i).file_size as usize).ok_or(NOT_FOUND)?;
    let mut data = vec![0u8; size];
    let mut n = size;
    let s = unsafe { ((*h.0).read)(h.0, &mut n, data.as_mut_ptr()) };
    if s != SUCCESS { return Err(s); }
    data.truncate(n);
    Ok(data)
}

// ---------------------------------------------------------------- the mirror's view of the firmware
/// A handle for the store's mirror: directory entries, whole-file reads and writes, delete.
pub struct FwHandle(FwFile);

fn efi_time(t: &EfiTime) -> Time { Time { year: t.year, month: t.month, day: t.day, hour: t.hour, min: t.minute, sec: t.second } }

impl RawHandle for FwHandle {
    fn next_entry(&mut self) -> Option<RawEntry> {
        let h = (self.0).0;
        let mut buf = vec![0u64; 128];                                    // 1 KiB, grown when a name is longer
        loop {
            let mut size = buf.len() * 8;
            // SAFETY: Read on a directory handle fills one EFI_FILE_INFO into our 8-byte aligned buffer.
            let s = unsafe { ((*h).read)(h, &mut size, buf.as_mut_ptr() as *mut u8) };
            if s == BUFFER_TOO_SMALL && size > buf.len() * 8 { buf = vec![0u64; size.div_ceil(8)]; continue; }
            if s != SUCCESS || size < FILE_INFO_NAME_OFFSET { return None; }       // error or end of the directory
            let hd = header(&buf);
            let n = (size.min(buf.len() * 8) - FILE_INFO_NAME_OFFSET) / 2;
            // SAFETY: the name follows the header, UCS-2, inside the buffer (n is clamped to it).
            let w = unsafe { core::slice::from_raw_parts((buf.as_ptr() as *const u8).add(FILE_INFO_NAME_OFFSET) as *const u16, n) };
            let name: String = char::decode_utf16(w.iter().copied().take_while(|&u| u != 0)).map(|r| r.unwrap_or('?')).collect();
            return Some(RawEntry { name, is_dir: hd.attribute & FILE_DIRECTORY != 0, size: hd.file_size, modified: efi_time(&hd.modify), attr: hd.attribute as u32 });
        }
    }
    fn set_position(&mut self, pos: u64) { let h = (self.0).0; unsafe { ((*h).set_position)(h, pos); } }
    fn read_all(&mut self, size: usize) -> Option<Vec<u8>> {
        let h = (self.0).0;
        let mut data = vec![0u8; size];
        let mut n = size;
        // SAFETY: reading into our buffer of `size` bytes.
        if unsafe { ((*h).read)(h, &mut n, data.as_mut_ptr()) } != SUCCESS { return None; }
        data.truncate(n);
        Some(data)
    }
    fn write_all(&mut self, data: &[u8]) -> bool {
        let h = (self.0).0;
        // flushed, so that a late failure is seen before the old version of the file is removed
        VolFile::write(&mut self.0, data) && unsafe { ((*h).flush)(h) } == SUCCESS
    }
    fn rename(self: Box<Self>, to: &str) -> bool {
        let h = (self.0).0;
        let Some(mut info) = info_of(h) else { return false };
        let mut name: Vec<u16> = alloc::vec![b'\\' as u16];
        name.extend(widen(to));                                          // "\a\b" + NUL
        let total = FILE_INFO_NAME_OFFSET + name.len() * 2;
        if total > info.len() * 8 { info.resize(total.div_ceil(8), 0); }
        // SAFETY: EFI_FILE_INFO with the new name after the header, inside the (grown) buffer; SetInfo on our handle.
        unsafe {
            (*(info.as_mut_ptr() as *mut FileInfoHeader)).size = total as u64;
            core::ptr::copy_nonoverlapping(name.as_ptr() as *const u8, (info.as_mut_ptr() as *mut u8).add(FILE_INFO_NAME_OFFSET), name.len() * 2);
            ((*h).set_info)(h, &FILE_INFO_GUID, total, info.as_ptr() as *const u8) == SUCCESS
        }
    }
    fn delete(self: Box<Self>) -> bool {
        let h = (self.0).0;
        core::mem::forget(self);                                          // Delete closes the handle itself
        // SAFETY: Delete on a handle we own; it consumes the handle.
        unsafe { ((*h).delete)(h) == SUCCESS }
    }
}

/// The boot volume as a `RawVolume` (what `VolBackend` mirrors the RAM store onto).
pub struct FwVolume;
impl RawVolume for FwVolume {
    fn open(&mut self, path: &str, kind: OpenKind) -> Option<Box<dyn RawHandle>> {
        let (mode, attr) = match kind {
            OpenKind::Read => (FILE_MODE_READ, 0),
            OpenKind::ReadWrite => (FILE_MODE_READ | FILE_MODE_WRITE, 0),
            OpenKind::CreateFile => (FILE_MODE_READ | FILE_MODE_WRITE | FILE_MODE_CREATE, 0),
            OpenKind::CreateDir => (FILE_MODE_READ | FILE_MODE_WRITE | FILE_MODE_CREATE, FILE_DIRECTORY),
        };
        let r = root();
        if r.is_null() { return None; }
        let mut h: *mut FileProtocol = null_mut();
        let w = widen(path);
        // SAFETY: Open on the root directory handle with a NUL terminated wide path.
        let s = unsafe { ((*r).open)(r, &mut h, w.as_ptr(), mode, attr) };
        if s == SUCCESS && !h.is_null() { Some(Box::new(FwHandle(FwFile(h)))) } else { None }
    }
}

}
