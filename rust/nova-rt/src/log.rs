//! The kernel log through the services protocol (version 4): safe wrappers around `log_*`. All of them are no-ops or
//! return empty results when the kernel is older or the program was not started by Nova.
use crate::services;
use alloc::string::String;
use alloc::vec::Vec;
use nova_sys::{LogEntry, Services, LOG_LEVELS};

/// The services table when it carries the log functions (version 4 or later).
fn table() -> Option<&'static Services> { services().filter(|s| s.version >= 4) }

/// Does this kernel have a log service?
pub fn available() -> bool { table().is_some() }

/// NUL-terminated copy of a name for the C ABI.
fn cstr(s: &str) -> Vec<u8> { let mut v = Vec::with_capacity(s.len() + 1); v.extend_from_slice(s.as_bytes()); v.push(0); v }

/// Copy up to `buf.len()` entries with sequence number >= `cursor`; returns how many and the cursor to continue with.
/// Entries the kernel overwrote before they were read are skipped (the first `seq` returned shows the gap).
pub fn read(cursor: u64, buf: &mut [LogEntry]) -> (usize, u64) {
    let Some(s) = table() else { return (0, cursor) };
    let mut next = cursor;
    // SAFETY: `buf` is valid for `buf.len()` records and `next` for one u64; the kernel writes at most `max` records.
    let n = unsafe { (s.log_read)(cursor, buf.as_mut_ptr(), buf.len() as u32, &mut next) };
    (n.max(0) as usize, next)
}

/// Name of facility number `index` ("kernel", "disk", ...), None past the last.
pub fn facility(index: u32) -> Option<String> {
    let s = table()?;
    // SAFETY: the kernel returns a NUL-terminated static string or null.
    let p = unsafe { (s.log_facility)(index) };
    if p.is_null() { return None; }
    let mut out = String::new();
    let mut i = 0;
    // SAFETY: reads up to the terminating NUL of that string
    unsafe { while *p.add(i) != 0 && i < 64 { out.push(*p.add(i) as char); i += 1; } }
    Some(out)
}

/// Forget every entry written so far (cursors stay valid).
pub fn clear() { if let Some(s) = table() { unsafe { (s.log_clear)() } } }

/// Threshold of a facility ("" = the global default); None when unknown.
pub fn level(facility: &str) -> Option<usize> {
    let s = table()?;
    let f = cstr(facility);
    // SAFETY: `f` is NUL terminated
    let l = unsafe { (s.log_get_level)(f.as_ptr()) };
    if l >= 0 { Some(l as usize) } else { None }
}

pub fn set_level(facility: &str, level: usize) -> bool {
    let Some(s) = table() else { return false };
    let f = cstr(facility);
    // SAFETY: `f` is NUL terminated
    unsafe { (s.log_set_level)(f.as_ptr(), level.min(LOG_LEVELS - 1) as i32) >= 0 }
}

/// Add a message (an unknown facility is "app"); level 0 critical .. 5 verbose.
pub fn write(facility: &str, level: usize, msg: &str) -> bool {
    let Some(s) = table() else { return false };
    let (f, m) = (cstr(facility), cstr(msg));
    // SAFETY: both strings are NUL terminated
    unsafe { (s.log_write)(f.as_ptr(), level.min(LOG_LEVELS - 1) as i32, m.as_ptr()) >= 0 }
}

/// "critical" .. "verbose".
pub fn level_name(level: usize) -> &'static str {
    ["critical", "error", "warning", "info", "debug", "verbose"].get(level).copied().unwrap_or("?")
}

/// 'C' 'E' 'W' 'I' 'D' 'V'.
pub fn level_letter(level: usize) -> char { b"CEWIDV".get(level).map_or('?', |&b| b as char) }
