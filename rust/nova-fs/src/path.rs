//! Path helpers: '/'-separated, absolute paths are "/", "/apps", "/a/b"; names compare case-insensitively.
use alloc::string::String;
use alloc::vec::Vec;
use core::cmp::Ordering;

/// Case-insensitive (ASCII) comparison, like the FAT volume.
pub fn cmp_ci(a: &str, b: &str) -> Ordering {
    let mut x = a.chars().map(|c| c.to_ascii_lowercase());
    let mut y = b.chars().map(|c| c.to_ascii_lowercase());
    loop {
        match (x.next(), y.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(p), Some(q)) => if p != q { return p.cmp(&q); },
        }
    }
}
pub fn eq_ci(a: &str, b: &str) -> bool { cmp_ci(a, b) == Ordering::Equal }

/// Case-insensitive suffix test; `ext` includes the dot and the name must be longer than it.
pub fn ends_with_ci(name: &str, ext: &str) -> bool {
    name.len() > ext.len() && name.is_char_boundary(name.len() - ext.len()) && eq_ci(&name[name.len() - ext.len()..], ext)
}

pub fn is_sep(c: char) -> bool { c == '/' || c == '\\' }

/// The last component ("/a/b" -> "b", "/" -> "").
pub fn base_of(path: &str) -> &str { path.rsplit('/').next().unwrap_or("") }

/// "/a/b" -> "/a", "/a" -> "/", "/" -> "/".
pub fn parent_of(path: &str) -> String {
    match path.rfind('/') {
        Some(0) | None => String::from("/"),
        Some(i) => String::from(&path[..i]),
    }
}

/// dir + name -> "/dir/name" ("/" + "x" -> "/x").
pub fn join(dir: &str, name: &str) -> String {
    let mut s = String::from(dir);
    if s.is_empty() || !s.ends_with('/') { s.push('/'); }
    s.push_str(name);
    s
}

/// `input` (typed by the user, '/' or '\' separated, absolute or relative to `dir`) -> an absolute path with "." and
/// ".." resolved; None when a component or the result is longer than `max`.
pub fn normalize(dir: &str, input: &str, max: usize) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    if !input.starts_with(is_sep) { parts.extend(dir.split('/').filter(|c| !c.is_empty())); }
    for comp in input.split(is_sep).filter(|c| !c.is_empty()) {
        match comp {
            "." => {}
            ".." => { parts.pop(); }
            c => { if c.len() >= max { return None; } parts.push(c); }
        }
    }
    let mut out = String::new();
    for p in &parts { out.push('/'); out.push_str(p); }
    if out.is_empty() { out.push('/'); }
    if out.len() >= max { None } else { Some(out) }
}

/// Is `path` equal to `dir` or below it (case-insensitive)? Everything is inside the root.
pub fn is_inside(path: &str, dir: &str) -> bool {
    if dir == "/" { return true; }
    if path.len() < dir.len() || !path.is_char_boundary(dir.len()) { return false; }
    eq_ci(&path[..dir.len()], dir) && (path.len() == dir.len() || path.as_bytes()[dir.len()] == b'/')
}

/// Absolute path for `p` relative to `cwd`.
pub fn resolve(cwd: &str, p: &str) -> String {
    normalize(cwd, p, usize::MAX).unwrap_or_else(|| String::from("/"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths() {
        assert_eq!(parent_of("/a/b"), "/a");
        assert_eq!(parent_of("/a"), "/");
        assert_eq!(parent_of("/"), "/");
        assert_eq!(join("/", "x"), "/x");
        assert_eq!(join("/a", "x"), "/a/x");
        assert_eq!(normalize("/a/b", "..\\c/./d", 260).unwrap(), "/a/c/d");
        assert_eq!(normalize("/a", "/x/../..", 260).unwrap(), "/");
        assert!(is_inside("/A/B/c", "/a/b") && !is_inside("/a/bc", "/a/b") && is_inside("/q", "/"));
        assert!(ends_with_ci("RUN.EFI", ".efi") && !ends_with_ci(".efi", ".efi"));
        assert_eq!(cmp_ci("abc", "ABD"), Ordering::Less);
    }
}
