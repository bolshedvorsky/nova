//! Firmware volume access: the boot volume's root directory through the Simple File System protocol (port of the file
//! half of src/kernel/disk.c). OWNER: the phase-5 store agent (RAM store mirror, rescan). Today it provides what the
//! skeleton needs: open the volume, read a file, test files/directories, a census for the boot log, and
//! `FirmwareVolume`, the `logfile::Volume` the log sink and nova.ini use.
//!
//! Rules that bite (CLAUDE.md): a directory handle keeps its read position (open a fresh one per listing); paths on the
//! wire are UCS-2 with backslashes, relative to the root.
use crate::global::Global;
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
        if unsafe { ((*self.0).read)(self.0, &mut n, buf.as_mut_ptr()) } == SUCCESS { Some(n) } else { None }
    }
    fn write(&mut self, data: &[u8]) -> bool {
        let mut n = data.len();
        unsafe { ((*self.0).write)(self.0, &mut n, data.as_ptr()) == SUCCESS && n == data.len() }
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
pub fn is_dir(path: &str) -> bool { path == "/" || stat(path).is_some_and(|(d, _)| d) }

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

/// Names (and directory flags) in a directory, without "." and "..". A fresh handle per call.
fn list(path: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let Some(h) = open_raw(path, FILE_MODE_READ).map(FwFile) else { return out };
    loop {
        let mut buf = vec![0u64; 128];
        let mut size = buf.len() * 8;
        let s = unsafe { ((*h.0).read)(h.0, &mut size, buf.as_mut_ptr() as *mut u8) };
        if s != SUCCESS || size == 0 { break; }
        let n = (size.min(buf.len() * 8) - FILE_INFO_NAME_OFFSET) / 2;
        let w = unsafe { core::slice::from_raw_parts((buf.as_ptr() as *const u8).add(FILE_INFO_NAME_OFFSET) as *const u16, n) };
        let name: String = char::decode_utf16(w.iter().copied().take_while(|&u| u != 0)).map(|r| r.unwrap_or('?')).collect();
        if name != "." && name != ".." { out.push((name, header(&buf).attribute & FILE_DIRECTORY != 0)); }
    }
    out
}

/// (files, directories) on the whole volume, for the boot log.
pub fn census() -> (usize, usize) {
    let (mut files, mut dirs) = (0, 0);
    let mut todo = vec![String::from("/")];
    while let Some(d) = todo.pop() {
        for (name, is_dir) in list(&d) {
            if is_dir { dirs += 1; todo.push(if d == "/" { alloc::format!("/{}", name) } else { alloc::format!("{}/{}", d, name) }); } else { files += 1; }
        }
    }
    (files, dirs)
}
