//! The filters: more find sort wc hex fc. Each reads a named file or, as the right side of a pipe, stdin.
use super::files::stopped;
use super::files::{get_input, msg, put_data};
use crate::cmd::{self, Command, Cx};
use crate::dos::vol::{self, lookup, token};
use crate::out;
use alloc::string::String;
use alloc::vec::Vec;

pub fn register() {
    cmd::register_all("dos", &[
        Command { name: "more", group: Some("Filters"), usage: "more [file]", help: "show text a page at a time", run: c_more },
        Command { name: "find", group: Some("Filters"), usage: "find [/i /n /v /c] \"text\" [files]", help: "search for text", run: c_find },
        Command { name: "sort", group: Some("Filters"), usage: "sort [/r] [file]", help: "sort lines", run: c_sort },
        Command { name: "wc", group: Some("Filters"), usage: "wc [file]", help: "count lines, words, bytes", run: c_wc },
        Command { name: "hex", group: Some("Filters"), usage: "hex [file]", help: "hexadecimal dump", run: c_hex },
        Command { name: "fc", group: Some("Filters"), usage: "fc file1 file2", help: "compare two files line by line", run: c_fc },
    ]);
}

/// The lines of `d` (without "\n" / "\r\n"); a final line without newline counts, an empty text has none.
fn lines(d: &[u8]) -> Vec<&[u8]> {
    let mut v: Vec<&[u8]> = d.split(|&c| c == b'\n').map(|l| l.strip_suffix(b"\r").unwrap_or(l)).collect();
    if d.last().is_none_or(|&c| c == b'\n') { v.pop(); }
    v
}

// ---------------------------------------------------------------- more
fn c_more(cx: &mut Cx, args: &str) {
    let Some(d) = get_input(cx, args) else { return };
    if cx.io.capturing() { put_data(cx, &d); return; }
    let page = cx.io.size().1.saturating_sub(2).max(1);
    let (mut n, mut start) = (0usize, 0usize);
    for (i, &c) in d.iter().enumerate() {
        if c != b'\n' { continue; }
        n += 1;
        if n < page || i + 1 >= d.len() { continue; }
        put_data(cx, &d[start..=i]); start = i + 1;
        cx.io.write_str("-- More -- (space/enter: continue, q: quit)");
        let k = cx.io.read_key();
        cx.io.write_str("\r                                          \r");
        if k.ch == b'q' as u16 || k.ch == b'Q' as u16 || k.scan == 0x17 { return; }
        n = if k.ch == 13 { page - 1 } else { 0 };
    }
    put_data(cx, &d[start..]);
    if d.last().is_some_and(|&c| c != b'\n') { cx.io.write_str("\n"); }
}

// ---------------------------------------------------------------- find
fn contains(l: &[u8], pat: &[u8], ci: bool) -> bool {
    pat.is_empty() || l.windows(pat.len()).any(|w| if ci { w.eq_ignore_ascii_case(pat) } else { w == pat })
}

fn find_in(cx: &mut Cx, d: &[u8], pat: &[u8], (ci, nums, inv, cnt): (bool, bool, bool, bool)) {
    let mut count = 0u64;
    for (i, l) in lines(d).iter().enumerate() {
        if stopped(cx) { return; }
        if contains(l, pat, ci) != inv {
            count += 1;
            if !cnt { if nums { out!(cx.io, "[{}]", i + 1); } put_data(cx, l); cx.io.write_str("\n"); }
        }
    }
    if cnt { out!(cx.io, "{}\n", count); }
}

fn c_find(cx: &mut Cx, args: &str) {
    let (mut ci, mut nums, mut inv, mut cnt) = (false, false, false, false);
    let mut a = args.trim_start();
    while a.starts_with('/') {
        match a.as_bytes().get(1).map(|c| c.to_ascii_lowercase()) {
            Some(b'i') => ci = true, Some(b'n') => nums = true, Some(b'v') => inv = true, Some(b'c') => cnt = true,
            _ => { cx.io.write_str("Invalid switch (use /i /n /v /c)\n"); cx.status = 1; return; }
        }
        a = a.get(2..).unwrap_or("").trim_start();
    }
    let (pat, rest): (String, &str) = if let Some(q) = a.strip_prefix('"') {
        let end = q.find('"').unwrap_or(q.len());
        (String::from(&q[..end]), q.get(end + 1..).unwrap_or(""))
    } else { let (t, r) = token(a); (String::from(t), r) };
    let mut rest = rest.trim_start();
    if pat.is_empty() { cx.io.write_str("Usage: find [/i] [/n] [/v] [/c] \"text\" [files...]\n"); cx.status = 1; return; }
    let opts = (ci, nums, inv, cnt);
    if rest.is_empty() {
        let Some(i) = crate::dos::stdin() else { cx.io.write_str("Required parameter missing (give a file name, or pipe data in)\n"); cx.status = 1; return };
        find_in(cx, &i, pat.as_bytes(), opts);
        return;
    }
    loop {
        let (w, r) = token(rest);
        if w.is_empty() { break; }
        rest = r;
        let (dir, list) = vol::matches(cx.fs, w).unwrap_or_default();
        if list.is_empty() { msg(cx, "File not found - ", w); cx.status = 1; }
        for e in list.iter().filter(|e| !e.is_dir && e.size <= vol::FILE_MAX) {
            let p = nova_fs::path::join(&dir, &e.name);
            msg(cx, "---------- ", p.trim_start_matches('/'));
            let d = vol::read_small(cx.fs, &p).unwrap_or_default();
            find_in(cx, &d, pat.as_bytes(), opts);
        }
    }
}

// ---------------------------------------------------------------- sort wc hex
const SORT_MAX: usize = 65536;

fn c_sort(cx: &mut Cx, args: &str) {
    let a = args.trim_start();
    let (rev, a) = if a.len() >= 2 && a.starts_with('/') && a.as_bytes()[1].eq_ignore_ascii_case(&b'r') { (true, &a[2..]) } else { (false, a) };
    let Some(d) = get_input(cx, a) else { return };
    let mut v = lines(&d);
    if v.len() > SORT_MAX { out!(cx.io, "SORT: too many lines (limit {})\n", SORT_MAX); cx.status = 1; return; }
    let key = |l: &[u8]| -> Vec<u8> { l.to_ascii_lowercase() };
    if rev { v.sort_by_key(|l| core::cmp::Reverse(key(l))); } else { v.sort_by_key(|l| key(l)); }   // both stable, like the C merge sort
    for l in v { if stopped(cx) { return; } put_data(cx, l); cx.io.write_str("\n"); }
}

fn c_wc(cx: &mut Cx, args: &str) {
    let Some(d) = get_input(cx, args) else { return };
    let lines = d.iter().filter(|&&c| c == b'\n').count() + usize::from(d.last().is_some_and(|&c| c != b'\n'));
    let words = d.split(|c| matches!(c, b' ' | b'\n' | b'\t' | b'\r')).filter(|w| !w.is_empty()).count();
    out!(cx.io, "{:>7} lines{:>7} words{:>7} bytes\n", lines, words, d.len());
}

fn c_hex(cx: &mut Cx, args: &str) {
    let Some(d) = get_input(cx, args) else { return };
    let width = if d.len() > 0xFFFF { 8 } else { 4 };
    for (row, chunk) in d.chunks(16).enumerate() {
        if stopped(cx) { return; }
        let mut s = alloc::format!("{:0w$X}  ", row * 16, w = width);
        for i in 0..16 {
            match chunk.get(i) { Some(b) => s.push_str(&alloc::format!("{:02X} ", b)), None => s.push_str("   ") }
            if i == 7 { s.push(' '); }
        }
        s.push(' ');
        s.extend(chunk.iter().map(|&c| if (32..127).contains(&c) { c as char } else { '.' }));
        s.push('\n');
        cx.io.write_str(&s);
    }
}

// ---------------------------------------------------------------- fc
fn c_fc(cx: &mut Cx, args: &str) {
    let (an, rest) = token(args);
    let (bn, _) = token(rest);
    if an.is_empty() || bn.is_empty() { cx.io.write_str("Usage: fc file1 file2\n"); cx.status = 1; return; }
    let Some(a) = lookup(cx.fs, an) else { msg(cx, "File not found - ", an); cx.status = 1; return };
    let Some(b) = lookup(cx.fs, bn) else { msg(cx, "File not found - ", bn); cx.status = 1; return };
    if a.big() || b.big() { cx.io.write_str("File too large to compare\n"); cx.status = 1; return; }
    let (da, db) = (vol::read_small(cx.fs, &a.abs).unwrap_or_default(), vol::read_small(cx.fs, &b.abs).unwrap_or_default());
    let (la, lb) = (lines(&da), lines(&db));
    let (na, nb) = (String::from(a.rel()), String::from(b.rel()));
    out!(cx.io, "Comparing files {} and {}\n", na, nb);
    let mut diffs = 0;
    for i in 0..la.len().max(lb.len()) {
        if la.get(i) == lb.get(i) { continue; }
        diffs += 1;
        if diffs > 10 { cx.io.write_str("(more differences not shown)\n"); break; }
        out!(cx.io, "***** line {}\n", i + 1);
        for (name, l) in [(&na, la.get(i)), (&nb, lb.get(i))] {
            out!(cx.io, "  {}: ", name);
            match l { Some(t) => put_data(cx, t), None => cx.io.write_str("(end of file)") }
            cx.io.write_str("\n");
        }
    }
    if diffs == 0 { cx.io.write_str("FC: no differences encountered\n"); } else { cx.status = 1; }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn line_splitting() {
        assert_eq!(lines(b"a\r\nb\n\nc"), [&b"a"[..], b"b", b"", b"c"]);
        assert_eq!(lines(b""), Vec::<&[u8]>::new());
        assert_eq!(lines(b"x\n"), [&b"x"[..]]);
        assert!(contains(b"Apple", b"app", true) && !contains(b"Apple", b"app", false) && contains(b"x", b"", false));
    }
}
