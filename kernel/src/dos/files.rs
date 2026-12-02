//! File and directory commands: dir type copy ren move xcopy cd md rd tree del chkdsk (port of the matching tools of
//! src/shell/dos.c, same messages, written on `nova_fs::Fs`). Files above `vol::FILE_MAX` are "big": they are listed,
//! run and deleted but never loaded, so type/copy/xcopy/ren/redirect refuse them exactly like the C kernel.
use crate::cmd::{self, Command, Cx};
use crate::dos::vol::{self, abs, canon, lookup, token, FILE_MAX};
use crate::dos::{self, stdin};
use crate::out;
use alloc::string::String;
use alloc::vec::Vec;
use nova_fs::{path, Fs};

pub fn register() {
    cmd::register_all("dos", &[
        Command { name: "dir", group: Some("Files"), usage: "dir [/w] [pattern]", help: "list files (wildcards * and ?)", run: c_dir },
        Command { name: "ls", group: None, usage: "", help: "", run: c_dir },
        Command { name: "type", group: Some("Files"), usage: "type <file>...", help: "show files", run: c_type },
        Command { name: "copy", group: Some("Files"), usage: "copy a[+b...] new", help: "copy or join files", run: c_copy },
        Command { name: "ren", group: Some("Files"), usage: "ren old new", help: "rename a file or directory", run: c_ren },
        Command { name: "rename", group: None, usage: "", help: "", run: c_ren },
        Command { name: "del", group: Some("Files"), usage: "del <pattern>...", help: "delete files (asks when wildcards used)", run: c_del },
        Command { name: "erase", group: None, usage: "", help: "", run: c_del },
        Command { name: "rm", group: None, usage: "", help: "", run: c_del },
        Command { name: "cd", group: Some("Files"), usage: "cd [directory]", help: "change / show the current directory", run: c_cd },
        Command { name: "chdir", group: None, usage: "", help: "", run: c_cd },
        Command { name: "md", group: Some("Files"), usage: "md <directory>...", help: "make directories", run: c_md },
        Command { name: "mkdir", group: None, usage: "", help: "", run: c_md },
        Command { name: "rd", group: Some("Files"), usage: "rd <directory>...", help: "remove empty directories", run: c_rd },
        Command { name: "rmdir", group: None, usage: "", help: "", run: c_rd },
        Command { name: "tree", group: Some("Files"), usage: "tree [directory]", help: "show the directory tree", run: c_tree },
        Command { name: "xcopy", group: Some("Files"), usage: "xcopy <src> <dest>", help: "copy a file or a whole directory tree", run: c_xcopy },
        Command { name: "move", group: Some("Files"), usage: "move <src> <dest>", help: "move or rename files and directories", run: c_ren },
        Command { name: "chkdsk", group: Some("Files"), usage: "chkdsk", help: "disk usage summary", run: c_chkdsk },
        Command { name: "df", group: None, usage: "", help: "", run: c_chkdsk },
    ]);
}

/// "<a><b>\n" (the C `msg`).
pub fn msg(cx: &mut Cx, a: &str, b: &str) { out!(cx.io, "{}{}\n", a, b); }

/// Print file data as text.
pub fn put_data(cx: &mut Cx, d: &[u8]) { cx.io.write_str(&vol::text(d)); }

/// The data a filter works on: the named file, or stdin (the left side of a pipe). Messages as the C `get_input`.
pub fn get_input(cx: &mut Cx, arg: &str) -> Option<Vec<u8>> {
    let (name, _) = token(arg);
    if !name.is_empty() {
        let Some(f) = lookup(cx.fs, name) else { msg(cx, "File not found - ", name); cx.status = 1; return None };
        if f.is_dir { msg(cx, "Access denied - ", name); cx.status = 1; return None; }
        if f.big() { msg(cx, "File too large for this command - ", name); cx.status = 1; return None; }
        return match vol::read_small(cx.fs, &f.abs) { Some(d) => Some(d), None => { msg(cx, "File not found - ", name); cx.status = 1; None } };
    }
    if let Some(i) = stdin() { return Some(i.as_ref().clone()); }
    cx.io.write_str("Required parameter missing (give a file name, or pipe data in)\n");
    cx.status = 1;
    None
}

/// Ctrl-C (or Esc) while printing a long listing: say so and stop.
pub(super) fn stopped(cx: &mut Cx) -> bool {
    let hit = cx.io.interrupted();
    if hit { cx.io.write_str("^C\n"); cx.status = 130; }
    hit
}

// ---------------------------------------------------------------- dir
fn c_dir(cx: &mut Cx, args: &str) {
    let (mut wide, mut pat) = (false, String::from("*"));
    let mut rest = args;
    loop {
        let (t, r) = token(rest);
        if t.is_empty() { break; }
        if t.len() == 2 && t.starts_with('/') && t.as_bytes()[1].eq_ignore_ascii_case(&b'w') { wide = true; } else { pat = String::from(t); }
        rest = r;
    }
    if !vol::has_wild(&pat) {                                      // "dir src" lists that directory
        if let Some(d) = lookup(cx.fs, &pat).filter(|d| d.is_dir) { pat = path::join(&d.abs, "*"); }
    }
    let Some((dir, list)) = vol::matches(cx.fs, &pat) else { cx.io.write_str("Invalid path\n"); cx.status = 1; return };
    out!(cx.io, " Volume in drive A is NOVA\n Directory of {}\n\n", dir);
    if list.is_empty() { cx.io.write_str("File not found\n"); cx.status = 1; return; }
    let (mut nf, mut nd, mut total) = (0u64, 0u64, 0u64);
    for (i, e) in list.iter().enumerate() {
        if stopped(cx) { return; }
        if e.is_dir { nd += 1; } else { nf += 1; total += e.size; }
        if wide { out!(cx.io, "{:<26}", e.name); if i % 3 == 2 { cx.io.write_str("\n"); } }
        else if e.is_dir { out!(cx.io, "{:<26}   <DIR>\n", e.name); } else { out!(cx.io, "{:<26}{:>8}\n", e.name, e.size); }
    }
    if wide && list.len() % 3 != 0 { cx.io.write_str("\n"); }
    out!(cx.io, "{:>9} file(s){:>10} bytes\n{:>9} dir(s)\n", nf, total, nd);
}

// ---------------------------------------------------------------- type
fn c_type(cx: &mut Cx, args: &str) {
    if args.trim().is_empty() {
        let Some(d) = get_input(cx, args) else { return };
        put_data(cx, &d);
        if d.last().is_some_and(|&c| c != b'\n') { cx.io.write_str("\n"); }
        return;
    }
    let mut rest = args;
    loop {
        let (name, r) = token(rest);
        if name.is_empty() { break; }
        rest = r;
        let Some(f) = lookup(cx.fs, name) else { msg(cx, "File not found - ", name); cx.status = 1; continue };
        if f.is_dir { msg(cx, "Access denied - ", name); cx.status = 1; continue; }
        if f.big() { msg(cx, "File too large to display - ", name); cx.status = 1; continue; }
        let d = vol::read_small(cx.fs, &f.abs).unwrap_or_default();
        for line in d.split_inclusive(|&c| c == b'\n') {
            if stopped(cx) { return; }
            put_data(cx, line);
        }
        if d.last().is_some_and(|&c| c != b'\n') { cx.io.write_str("\n"); }
    }
}

// ---------------------------------------------------------------- copy
fn c_copy(cx: &mut Cx, args: &str) {
    let (src, rest) = token(args);
    let (dst, _) = token(rest);
    if src.is_empty() || dst.is_empty() { cx.io.write_str("Usage: copy file[+file...] newname|directory     (directories: xcopy)\n"); cx.status = 1; return; }
    let (mut data, mut firstname, mut sources) = (Vec::new(), String::new(), Vec::new());
    for part in src.split('+') {
        let Some(f) = lookup(cx.fs, part) else { msg(cx, "File not found - ", part); cx.status = 1; return };
        if f.is_dir { msg(cx, "Is a directory (use xcopy) - ", part); cx.status = 1; return; }
        if f.big() { msg(cx, "File too large to copy - ", part); cx.status = 1; return; }
        if firstname.is_empty() { firstname = String::from(path::base_of(&f.abs)); }
        let d = vol::read_small(cx.fs, &f.abs).unwrap_or_default();
        if (data.len() + d.len()) as u64 > FILE_MAX { cx.io.write_str("Result too large\n"); cx.status = 1; return; }
        data.extend_from_slice(&d);
        sources.push(f.abs);
    }
    let Some(mut dabs) = abs(dst) else { cx.io.write_str("Invalid destination\n"); cx.status = 1; return };
    if let Some(d) = canon(cx.fs, &dabs).filter(|d| d.is_dir) { dabs = path::join(&d.abs, &firstname); }   // into a directory, keep the name
    let existing = canon(cx.fs, &dabs);
    if existing.as_ref().is_some_and(|d| d.big()) { cx.io.write_str("Destination is a large file: not overwritten\n"); cx.status = 1; return; }
    if existing.as_ref().is_some_and(|d| sources.iter().any(|s| path::eq_ci(s, &d.abs))) { cx.io.write_str("The file cannot be copied onto itself\n"); cx.status = 1; return; }
    if nova_fs::write_file(cx.fs, &dabs, &data).is_err() { cx.io.write_str("Cannot create destination (missing directory, bad name or disk full)\n"); cx.status = 1; return; }
    cx.io.write_str("        1 file(s) copied\n");
}

// ---------------------------------------------------------------- ren / move / xcopy
/// Where `nw` should go for a rename/move/xcopy of `src`: into an existing directory, next to the source (plain name,
/// when `sibling_ok`), or the path as typed.
fn dest_path(fs: &mut dyn Fs, src: &str, nw: &str, sibling_ok: bool) -> Option<String> {
    if let Some(d) = lookup(fs, nw).filter(|d| d.is_dir) { return Some(path::join(&d.abs, path::base_of(src))); }
    if sibling_ok && !nw.contains(['/', '\\']) { return Some(path::join(&path::parent_of(src), nw)); }
    abs(nw)
}

/// Copy or move a file or a directory tree (C `tree_op`). Big files cannot be copied or moved.
fn tree_op(fs: &mut dyn Fs, src: &str, dst: &str, mv: bool, depth: u32) -> bool {
    let Some(f) = canon(fs, src) else { return false };
    if depth >= 12 || src == dst || f.big() { return false; }
    let existing = canon(fs, dst);
    if let Some(e) = existing.as_ref().filter(|e| path::eq_ci(&e.abs, &f.abs)) {      // the same entry: only the letter case changes
        if f.is_dir || e.abs == dst { return !f.is_dir; }
        let tmp = path::join(&path::parent_of(dst), "~rename.tmp");
        return fs.rename(src, &tmp).is_ok() && (fs.rename(&tmp, dst).is_ok() || { let _ = fs.rename(&tmp, src); false });
    }
    if mv && existing.is_none() && fs.rename(src, dst).is_ok() { return true; }
    if !f.is_dir {
        let Some(d) = vol::read_small(fs, &f.abs) else { return false };
        if existing.as_ref().is_some_and(|e| e.is_dir || e.big()) || nova_fs::write_file(fs, dst, &d).is_err() { return false; }
        return !mv || fs.remove_file(&f.abs).is_ok();
    }
    if path::is_inside(dst, src) { return false; }                                  // a directory into itself
    if !existing.as_ref().is_some_and(|e| e.is_dir) && fs.create_dir(dst).is_err() { return false; }
    let mut ok = true;
    for e in fs.list(&f.abs, 4096).unwrap_or_default() {
        ok &= tree_op(fs, &path::join(&f.abs, &e.name), &path::join(dst, &e.name), mv, depth + 1);
    }
    if mv && ok { ok = fs.remove_dir(&f.abs).is_ok(); }
    ok
}

fn c_ren(cx: &mut Cx, args: &str) {
    let (a, rest) = token(args);
    let (b, _) = token(rest);
    if a.is_empty() || b.is_empty() { cx.io.write_str("Usage: ren old new     (also moves: move file directory)\n"); cx.status = 1; return; }
    let Some(f) = lookup(cx.fs, a) else { msg(cx, "File not found - ", a); cx.status = 1; return };
    let Some(dst) = dest_path(cx.fs, &f.abs, b, true) else { cx.io.write_str("Invalid destination\n"); cx.status = 1; return };
    if canon(cx.fs, &dst).is_some_and(|e| !path::eq_ci(&e.abs, &f.abs)) { cx.io.write_str("Duplicate file name or file not found\n"); cx.status = 1; return; }
    if !tree_op(cx.fs, &f.abs, &dst, true, 0) { cx.io.write_str("Cannot rename/move (bad destination, or a directory into itself)\n"); cx.status = 1; }
}

fn c_xcopy(cx: &mut Cx, args: &str) {
    let (a, rest) = token(args);
    let (b, _) = token(rest);
    if a.is_empty() || b.is_empty() { cx.io.write_str("Usage: xcopy file|directory destination\n"); cx.status = 1; return; }
    let Some(f) = lookup(cx.fs, a) else { msg(cx, "File not found - ", a); cx.status = 1; return };
    let Some(dst) = dest_path(cx.fs, &f.abs, b, false) else { cx.io.write_str("Invalid destination\n"); cx.status = 1; return };
    if !tree_op(cx.fs, &f.abs, &dst, false, 0) { cx.io.write_str("Cannot copy (bad destination, directory into itself, or disk full)\n"); cx.status = 1; }
}

// ---------------------------------------------------------------- directories
fn c_cd(cx: &mut Cx, args: &str) {
    let (a, _) = token(args);
    if a.is_empty() { out!(cx.io, "{}\n", dos::cwd()); return; }
    match lookup(cx.fs, a) {
        Some(d) if d.is_dir => dos::set_cwd(&d.abs),
        _ => { cx.io.write_str("The system cannot find the path specified\n"); cx.status = 1; }
    }
}

fn c_md(cx: &mut Cx, args: &str) {
    let mut rest = args;
    loop {
        let (a, r) = token(rest);
        if a.is_empty() { break; }
        rest = r;
        let ok = abs(a).is_some_and(|p| cx.fs.create_dir(&p).is_ok());
        if !ok { msg(cx, "Cannot create directory (exists, bad path or disk full) - ", a); cx.status = 1; }
    }
}

fn c_rd(cx: &mut Cx, args: &str) {
    let mut rest = args;
    loop {
        let (a, r) = token(rest);
        if a.is_empty() { break; }
        rest = r;
        let Some(d) = lookup(cx.fs, a).filter(|d| d.is_dir) else { msg(cx, "Directory not found - ", a); cx.status = 1; continue };
        if cx.fs.remove_dir(&d.abs).is_err() { msg(cx, "Directory not empty - ", a); cx.status = 1; }
    }
}

/// False when Ctrl-C stopped the listing.
fn tree_print(cx: &mut Cx, dir: &str, depth: usize) -> bool {
    if depth > 8 { return true; }
    let list = vol::list_sorted(cx.fs, dir);
    for (i, e) in list.iter().enumerate() {
        if stopped(cx) { return false; }
        for _ in 0..depth { cx.io.write_str("|   "); }
        out!(cx.io, "{}{}{}\n", if i + 1 == list.len() { "`-- " } else { "+-- " }, e.name, if e.is_dir { "/" } else { "" });
        if e.is_dir && !tree_print(cx, &path::join(dir, &e.name), depth + 1) { return false; }
    }
    true
}

fn c_tree(cx: &mut Cx, args: &str) {
    let (a, _) = token(args);
    let dir = if a.is_empty() { dos::cwd() } else {
        match lookup(cx.fs, a).filter(|d| d.is_dir) { Some(d) => d.abs, None => { msg(cx, "Directory not found - ", a); cx.status = 1; return } }
    };
    out!(cx.io, "{}\n", dir);
    tree_print(cx, &dir, 0);
}

// ---------------------------------------------------------------- del
fn c_del(cx: &mut Cx, args: &str) {
    let (mut total, mut rest) = (0u32, args);
    loop {
        let (pat, r) = token(rest);
        if pat.is_empty() { break; }
        rest = r;
        let (dir, all) = vol::matches(cx.fs, pat).unwrap_or_default();
        let files: Vec<_> = all.iter().filter(|e| !e.is_dir).collect();
        if files.is_empty() {
            msg(cx, if all.is_empty() { "File not found - " } else { "Not a file (use rd for directories) - " }, pat);
            cx.status = 1; continue;
        }
        if vol::has_wild(pat) {
            out!(cx.io, "All files matching {} will be deleted! Are you sure (Y/N)? ", pat);
            let k = cx.io.read_key();
            let c = char::from_u32(k.ch as u32).unwrap_or(' ');
            out!(cx.io, "{}\n", c);
            if c != 'y' && c != 'Y' { continue; }
        }
        for e in files { if cx.fs.remove_file(&path::join(&dir, &e.name)).is_ok() { total += 1; } }
    }
    if total > 1 { out!(cx.io, "{:>8} file(s) deleted\n", total); }
}

// ---------------------------------------------------------------- chkdsk
/// (bytes, files, directories) of the whole volume.
fn count_tree(fs: &mut dyn Fs, dir: &str, acc: &mut (u64, u64, u64)) {
    for e in fs.list(dir, 4096).unwrap_or_default() {
        if e.is_dir { acc.2 += 1; count_tree(fs, &path::join(dir, &e.name), acc); } else { acc.0 += e.size; acc.1 += 1; }
    }
}

fn c_chkdsk(cx: &mut Cx, _: &str) {
    let mut acc = (0, 0, 0);
    count_tree(cx.fs, "/", &mut acc);
    let free = vol::MAX_ENTRIES as i64 - (acc.1 + acc.2) as i64;
    out!(cx.io, " Nova disk status\n\n{:>10} bytes in {} file(s) and {} dir(s)\n{:>10} entries free of {}\n{:>10} bytes max per file\n",
         acc.0, acc.1, acc.2, free, vol::MAX_ENTRIES, FILE_MAX);
}
