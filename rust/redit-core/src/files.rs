//! The file side of the editor: names, reading a whole file, writing it. Names are case-insensitive (FAT volume) and may
//! use '/' or '\' as separators.
use crate::doc::FILESZ;
use alloc::string::String;
use alloc::vec::Vec;
use nova_fs::path::is_sep;
use nova_fs::{Fs, FsError};

/// Why a file could not be read (the C editor's R_* codes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadError { Missing, IsDir, TooBig, Other }

/// Does the directory a new file would be created in exist? (A bare name goes to the current directory.)
pub fn parent_ok<F: Fs>(fs: &mut F, name: &str) -> bool {
    let Some(i) = name.rfind(is_sep) else { return true };
    let dir = if i == 0 { &name[..1] } else { &name[..i] };           // drop the separator but keep a lone "/"
    fs.stat(dir).map(|s| s.is_dir).unwrap_or(false)
}

/// Read a whole file (at most `FILESZ` bytes). Missing, directory, too big and read errors are told apart.
pub fn slurp<F: Fs>(fs: &mut F, name: &str) -> Result<Vec<u8>, ReadError> {
    let st = match fs.stat(name) {
        Ok(s) => s,
        Err(FsError::NotFound) => return Err(ReadError::Missing),
        Err(_) => return Err(ReadError::Other),
    };
    if st.is_dir { return Err(ReadError::IsDir); }
    if st.size > FILESZ as u64 { return Err(ReadError::TooBig); }
    nova_fs::read_file(fs, name, FILESZ).map_err(|_| ReadError::Other)
}

/// Write `data` to `name` (created when missing, replaced otherwise) and tell the kernel the volume changed.
pub fn store<F: Fs>(fs: &mut F, name: &str, data: &[u8]) -> bool {
    let ok = nova_fs::write_file(fs, name, data).is_ok();
    fs.rescan();
    ok
}

/// Same file name? (ASCII case-insensitive, no path normalisation: the names are compared as typed.)
pub fn same_name(a: &str, b: &str) -> bool { nova_fs::path::eq_ci(a, b) }

/// Printable ASCII as is, tab as a space, everything else as '.'.
pub fn visible(c: u8) -> char { if (32..127).contains(&c) { c as char } else if c == b'\t' { ' ' } else { '.' } }

/// Cut `s` to at most `max` characters.
pub fn clip(s: &str, max: usize) -> String { s.chars().take(max).collect() }
