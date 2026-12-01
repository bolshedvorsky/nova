//! File operations of the commander on any `Fs`: copying and moving files and whole directory trees, deleting trees.
//! Safety rules (same as the C nc): nothing is ever overwritten, a half-written copy is removed again, a directory never
//! goes into itself, trees are limited to `MAXDEPTH` levels.
use alloc::string::String;
use nova_fs::{path, Fs, FsError, OpenMode};

pub const MAXDEPTH: usize = 12;

/// Copy one file; never overwrites (the destination is created exclusively); a failed copy is removed again.
pub fn copy_file<F: Fs>(fs: &mut F, src: &str, dst: &str) -> bool {
    let Ok(input) = fs.open(src, OpenMode::Read) else { return false };
    let Ok(out) = fs.open(dst, OpenMode::CreateNew) else { let _ = fs.close(input); return false };
    let mut ok = true;
    let mut buf = [0u8; 16384];
    while ok {
        match fs.read(input, &mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let mut off = 0;
                while ok && off < n {
                    match fs.write(out, &buf[off..n]) { Ok(w) if w > 0 => off += w, _ => ok = false }
                }
            }
            Err(_) => ok = false,
        }
    }
    let _ = fs.close(input);
    if fs.close(out).is_err() { ok = false; }
    if !ok { let _ = fs.remove_file(dst); }
    ok
}

/// Copy a file or a whole directory tree to a destination that does not exist yet.
pub fn copy_tree<F: Fs>(fs: &mut F, src: &str, dst: &str, depth: usize) -> bool {
    if depth >= MAXDEPTH { return false; }
    let Ok(st) = fs.stat(src) else { return false };
    if !st.is_dir { return copy_file(fs, src, dst); }
    if fs.create_dir(dst).is_err() { return false; }
    let Ok(entries) = fs.list(src, usize::MAX) else { return false };
    let mut ok = true;
    for e in entries {
        if !copy_tree(fs, &path::join(src, &e.name), &path::join(dst, &e.name), depth + 1) { ok = false; }
    }
    ok
}

/// The first real entry of a directory. A fresh listing every time, so deleting while walking cannot skip anything.
fn first_entry<F: Fs>(fs: &mut F, dir: &str) -> Option<String> {
    fs.list(dir, 1).ok().and_then(|v| v.into_iter().next()).map(|e| e.name)
}

/// Delete a file, or a directory with everything in it (files first, then the empty directories).
pub fn remove_tree<F: Fs>(fs: &mut F, p: &str, depth: usize) -> bool {
    if depth >= MAXDEPTH { return false; }
    let Ok(st) = fs.stat(p) else { return false };
    if !st.is_dir { return fs.remove_file(p).is_ok(); }
    while let Some(name) = first_entry(fs, p) {
        if !remove_tree(fs, &path::join(p, &name), depth + 1) { return false; }
    }
    fs.remove_dir(p).is_ok()
}

/// Rename that only changes the letter case ("Notes" -> "NOTES"): the volume treats both as one name, so go through a
/// temporary name.
pub fn case_rename<F: Fs>(fs: &mut F, src: &str, dst: &str) -> bool {
    let mut tmp = String::from(src);
    tmp.push_str(".nctmp");
    if fs.stat(&tmp).is_ok() || fs.rename(src, &tmp).is_err() { return false; }
    if fs.rename(&tmp, dst).is_err() { let _ = fs.rename(&tmp, src); return false; }
    true
}

/// Move: rename when the volume allows it, else copy the tree and delete the original (only if every part was copied).
pub fn move_path<F: Fs>(fs: &mut F, src: &str, dst: &str) -> bool {
    match fs.rename(src, dst) {
        Ok(()) => true,
        Err(FsError::Exists) => false,
        Err(_) => copy_tree(fs, src, dst, 0) && remove_tree(fs, src, 0),
    }
}
