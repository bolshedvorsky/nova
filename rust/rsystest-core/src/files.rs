//! File API on whatever `Fs` is plugged in (the firmware volume on the VM, a temp directory on the host).
use crate::sys::Sys;
use crate::tester::Tester;
use crate::{check, check_eq, Config};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use nova_fs::path::{eq_ci, join};
use nova_fs::{read_file, write_file, Fs, FsError, OpenMode};

fn names<F: Fs>(fs: &mut F, dir: &str) -> Vec<String> {
    let mut n: Vec<String> = fs.list(dir, 1000).map(|v| v.into_iter().map(|e| e.name).collect()).unwrap_or_default();
    n.sort();
    n
}

/// Remove a directory tree (also leftovers of an earlier failed run).
fn rm_tree<F: Fs>(fs: &mut F, dir: &str) {
    if let Ok(list) = fs.list(dir, 1000) {
        for e in list {
            let p = join(dir, &e.name);
            if e.is_dir { rm_tree(fs, &p); } else { let _ = fs.remove_file(&p); }
        }
    }
    let _ = fs.remove_dir(dir);
}

fn fresh<F: Fs>(fs: &mut F, dir: &str) -> bool { rm_tree(fs, dir); fs.create_dir(dir).is_ok() }

pub fn basic<F: Fs>(t: &mut Tester, fs: &mut F, cfg: &Config) {
    t.begin("files: create, read, write, append, truncate, rename, delete");
    let d = cfg.scratch;
    check!(t, fresh(fs, d));
    check!(t, fs.stat(d).map(|s| s.is_dir).unwrap_or(false));
    check!(t, fs.create_dir(d).is_err());                                  // already there
    let a = join(d, "a.txt");
    check!(t, write_file(fs, &a, b"hello").is_ok());
    check_eq!(t, read_file(fs, &a, 100), Ok(b"hello".to_vec()));
    check_eq!(t, fs.stat(&a).map(|s| (s.is_dir, s.size)), Ok((false, 5)));
    // names are case-insensitive (FAT), and keep the case they were created with
    check_eq!(t, read_file(fs, &join(d, "A.TXT"), 100), Ok(b"hello".to_vec()));
    check!(t, fs.open(&join(d, "A.Txt"), OpenMode::Create).map(|fd| fs.close(fd)).is_ok());
    check_eq!(t, names(fs, d), ["a.txt"]);
    // append: read to the end, then write there
    let fd = fs.open(&a, OpenMode::Write).unwrap();
    let mut buf = [0u8; 16];
    let n = fs.read(fd, &mut buf).unwrap_or(0);
    check_eq!(t, n, 5);
    check!(t, fs.write(fd, b", world").is_ok() && fs.close(fd).is_ok());
    check_eq!(t, read_file(fs, &a, 100), Ok(b"hello, world".to_vec()));
    // truncate shortens, extend zero-fills
    let fd = fs.open(&a, OpenMode::Write).unwrap();
    check!(t, fs.set_len(fd, 2).is_ok() && fs.close(fd).is_ok());
    check_eq!(t, read_file(fs, &a, 100), Ok(b"he".to_vec()));
    let fd = fs.open(&a, OpenMode::Write).unwrap();
    check!(t, fs.set_len(fd, 6).is_ok() && fs.close(fd).is_ok());
    check_eq!(t, read_file(fs, &a, 100), Ok(b"he\0\0\0\0".to_vec()));
    // open modes
    check!(t, matches!(fs.open(&a, OpenMode::CreateNew), Err(FsError::Exists)));
    check!(t, matches!(fs.open(&join(d, "missing"), OpenMode::Read), Err(FsError::NotFound)));
    check!(t, matches!(fs.open(&join(d, "missing"), OpenMode::Write), Err(FsError::NotFound)));
    check!(t, write_file(fs, &a, b"x").is_ok());                           // Truncate mode replaces the content
    check_eq!(t, read_file(fs, &a, 100), Ok(b"x".to_vec()));
    // relative and absolute names agree
    let abs = join(&fs.cwd(), &a);
    check_eq!(t, read_file(fs, &abs, 100), Ok(b"x".to_vec()));
    // rename, also onto an existing name (refused), then delete
    let b = join(d, "b.txt");
    check!(t, fs.rename(&a, &b).is_ok());
    check!(t, fs.stat(&a).is_err());
    check_eq!(t, read_file(fs, &b, 100), Ok(b"x".to_vec()));
    check!(t, write_file(fs, &a, b"other").is_ok());
    check!(t, fs.rename(&a, &b).is_err());
    check_eq!(t, read_file(fs, &b, 100), Ok(b"x".to_vec()));
    check!(t, fs.rename(&b, &join(d, "B.TXT")).is_ok() || true);          // case-only rename: either way the file survives
    check!(t, fs.remove_file(&a).is_ok());
    check!(t, matches!(fs.stat(&a), Err(FsError::NotFound)));
    check!(t, matches!(fs.remove_file(&a), Err(_)));
    check_eq!(t, names(fs, d).len(), 1);
    t.end();
}

pub fn directories<F: Fs>(t: &mut Tester, fs: &mut F, cfg: &Config) {
    t.begin("files: directories and listings");
    let d = cfg.scratch;
    check!(t, fresh(fs, d));
    let sub = join(d, "sub");
    check!(t, fs.create_dir(&sub).is_ok());
    check!(t, fs.create_dir(&join(&sub, "deep")).is_ok());
    check!(t, write_file(fs, &join(&sub, "deep/f.txt"), b"deep").is_ok());
    check_eq!(t, read_file(fs, &join(d, "SUB/Deep/F.TXT"), 100), Ok(b"deep".to_vec()));
    // many entries; a fresh directory handle lists everything every time (UEFI handles keep their position)
    for i in 0..40 { check!(t, write_file(fs, &join(d, &format!("file{:02}.txt", i)), b"x").is_ok()); }
    let first = names(fs, d);
    let second = names(fs, d);
    check_eq!(t, first.len(), 41);
    check_eq!(t, first.clone(), second);
    check!(t, first.iter().any(|n| eq_ci(n, "SUB")) && first.iter().any(|n| n == "file39.txt"));
    check_eq!(t, fs.list(d, 10).map(|v| v.len()), Ok(10));
    check!(t, fs.list(d, 1000).map(|v| v.iter().any(|e| e.is_dir && e.name == "sub")).unwrap_or(false));
    check!(t, matches!(fs.list(&join(d, "file00.txt"), 10), Err(_)));
    check!(t, fs.list(&join(d, "nope"), 10).is_err());
    // an empty directory lists as empty; removing a non-empty one is refused, an empty one works
    check!(t, fs.create_dir(&join(d, "empty")).is_ok());
    check_eq!(t, names(fs, &join(d, "empty")).len(), 0);
    check!(t, fs.remove_dir(&sub).is_err() && fs.stat(&sub).is_ok());
    check!(t, fs.remove_dir(&join(d, "empty")).is_ok());
    check!(t, matches!(fs.open(&sub, OpenMode::Read), Err(FsError::IsDir)));
    // moving a file between directories
    check!(t, fs.rename(&join(d, "file00.txt"), &join(&sub, "moved.txt")).is_ok());
    check_eq!(t, names(fs, &sub), ["deep", "moved.txt"]);
    rm_tree(fs, d);
    check!(t, fs.stat(d).is_err());
    t.end();
}

pub fn big_file<F: Fs>(t: &mut Tester, fs: &mut F, cfg: &Config) {
    t.begin("files: 300 KB file");
    let d = cfg.scratch;
    check!(t, fresh(fs, d));
    let p = join(d, "big.bin");
    let data: Vec<u8> = (0..300 * 1024usize).map(|i| (i.wrapping_mul(7) + i / 251) as u8).collect();
    // written in odd-sized pieces, read back in other odd-sized pieces
    let fd = fs.open(&p, OpenMode::Truncate).unwrap();
    let (mut off, mut ok) = (0, true);
    while off < data.len() {
        let n = (4099 + off % 13).min(data.len() - off);
        match fs.write(fd, &data[off..off + n]) { Ok(w) if w > 0 => off += w, _ => { ok = false; break; } }
    }
    check!(t, ok && fs.close(fd).is_ok());
    check_eq!(t, fs.stat(&p).map(|s| s.size), Ok(300 * 1024));
    check!(t, read_file(fs, &p, usize::MAX).map(|r| r == data).unwrap_or(false));
    let fd = fs.open(&p, OpenMode::Read).unwrap();
    let (mut got, mut buf) = (Vec::new(), [0u8; 1000]);
    loop { match fs.read(fd, &mut buf) { Ok(0) | Err(_) => break, Ok(n) => got.extend_from_slice(&buf[..n]) } }
    check!(t, fs.close(fd).is_ok() && got == data);
    // shrink and grow again
    let fd = fs.open(&p, OpenMode::Write).unwrap();
    check!(t, fs.set_len(fd, 1000).is_ok() && fs.close(fd).is_ok());
    check_eq!(t, fs.stat(&p).map(|s| s.size), Ok(1000));
    check!(t, read_file(fs, &p, usize::MAX).map(|r| r == data[..1000]).unwrap_or(false));
    rm_tree(fs, d);
    t.end();
}

pub fn rescan<S: Sys, F: Fs>(t: &mut Tester, sys: &mut S, fs: &mut F, cfg: &Config) {
    t.begin("files: disk_rescan makes changes visible to the kernel");
    let d = cfg.scratch;
    check!(t, fresh(fs, d));
    check!(t, write_file(fs, &join(d, "seen.txt"), b"visible to the shell").is_ok());
    fs.rescan();
    sys.disk_rescan();
    let line = format!("type {}/seen.txt", d);
    match sys.run_command(&line, None, None, true) {
        Some(o) => { check_eq!(t, o.status, 0); check!(t, String::from_utf8_lossy(&o.out).contains("visible to the shell")); }
        None => check!(t, false),
    }
    rm_tree(fs, d);
    fs.rescan();
    sys.disk_rescan();
    t.end();
}
