//! The file commands built into the shell: cd tree df, and `get_input`/`put_data` for `more`. The other tools are
//! programs (apps/coreutils).
use crate::cmd::{self, Command, Cx};
use crate::dos::vol::{self, lookup, token, FILE_MAX};
use crate::dos::{self, stdin};
use crate::out;
use alloc::vec::Vec;
use nova_fs::{path, Fs};

pub fn register() {
    cmd::register_all("dos", &[
        Command { name: "cd", group: Some("Files"), usage: "cd [directory]", help: "change the current directory (no argument: home)", run: c_cd },
        Command { name: "tree", group: Some("Files"), usage: "tree [directory]", help: "show the directory tree", run: c_tree },
        Command { name: "df", group: Some("Files"), usage: "df", help: "disk usage summary", run: c_df },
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

// ---------------------------------------------------------------- directories
fn c_cd(cx: &mut Cx, args: &str) {
    let (a, _) = token(args);
    let home = dos::getenv("HOME").unwrap_or_else(|| alloc::string::String::from("/"));
    let a = if a.is_empty() { home.as_str() } else { a };
    match lookup(cx.fs, a) {
        Some(d) if d.is_dir => dos::set_cwd(&d.abs),
        _ => { out!(cx.io, "cd: {}: no such directory\n", a); cx.status = 1; }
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

// ---------------------------------------------------------------- df
/// (bytes, files, directories) of the whole volume.
fn count_tree(fs: &mut dyn Fs, dir: &str, acc: &mut (u64, u64, u64)) {
    for e in fs.list(dir, 4096).unwrap_or_default() {
        if e.is_dir { acc.2 += 1; count_tree(fs, &path::join(dir, &e.name), acc); } else { acc.0 += e.size; acc.1 += 1; }
    }
}

fn c_df(cx: &mut Cx, _: &str) {
    let mut acc = (0, 0, 0);
    count_tree(cx.fs, "/", &mut acc);
    let free = vol::MAX_ENTRIES as i64 - (acc.1 + acc.2) as i64;
    out!(cx.io, " Nova disk status\n\n{:>10} bytes in {} file(s) and {} dir(s)\n{:>10} entries free of {}\n{:>10} bytes max per file\n",
         acc.0, acc.1, acc.2, free, vol::MAX_ENTRIES, FILE_MAX);
}
