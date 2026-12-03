//! Files and directories: ls rm cp mv touch du find pwd which tee basename dirname.
use crate::{exists_file, glob, globs, wild, Env, Opts, DEPTH_MAX, FILE_MAX, LIST_MAX};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use nova_fs::{path, DirEntry, OpenMode};

type Res = Result<i32, String>;

fn entries(env: &mut Env, dir: &str) -> Vec<DirEntry> {
    let at = env.abs(dir);
    let mut v = env.fs.list(&at, LIST_MAX).unwrap_or_default();
    v.sort_by(|a, b| path::cmp_ci(&a.name, &b.name));
    v
}

fn is_dir(env: &mut Env, p: &str) -> bool { let at = env.abs(p); env.fs.stat(&at).is_ok_and(|s| s.is_dir) }

fn human(n: u64) -> String {
    if n < 1024 { return format!("{}", n); }
    let (mut v, mut u) = (n * 10 / 1024, 0);
    while v >= 10240 && u < 2 { v /= 1024; u += 1; }
    format!("{}.{}{}", v / 10, v % 10, ['K', 'M', 'G'][u])
}

fn show(env: &mut Env, o: &Opts, list: &[DirEntry]) {
    let label = |e: &DirEntry| if e.is_dir { format!("{}/", e.name) } else { e.name.clone() };
    if o.has('l') {
        for e in list {
            let size = if o.has('h') { human(e.size) } else { e.size.to_string() };
            let t = e.modified;
            env.say(&format!("{} {:>9} {:04}-{:02}-{:02} {:02}:{:02} {}\n", if e.is_dir { 'd' } else { '-' }, size, t.year, t.month, t.day, t.hour, t.min, label(e)));
        }
    } else if o.has('1') || env.piped_out {
        for e in list { env.say(&format!("{}\n", label(e))); }
    } else if !list.is_empty() {
        // columns, filled downwards, 80 characters wide
        let names: Vec<String> = list.iter().map(label).collect();
        let width = names.iter().map(|n| n.chars().count()).max().unwrap_or(0) + 2;
        let cols = (80 / width).max(1);
        let rows = names.len().div_ceil(cols);
        for r in 0..rows {
            let mut line = String::new();
            for n in names.iter().skip(r).step_by(rows) { line.push_str(&format!("{:<w$}", n, w = width)); }
            env.say(line.trim_end());
            env.say("\n");
        }
    }
}

pub fn ls(env: &mut Env, args: &[String]) -> Res {
    let o = Opts::parse(args, "la1hRd", "")?;
    let named = if o.rest.is_empty() { Vec::from([String::from(".")]) } else { globs(env, &o.rest) };
    let (mut files, mut dirs, mut status) = (Vec::new(), Vec::new(), 0);
    for p in &named {
        let at = env.abs(p);
        match env.fs.stat(&at) {
            Ok(s) if s.is_dir && !o.has('d') => dirs.push(p.clone()),
            Ok(s) => files.push(DirEntry { name: p.clone(), is_dir: s.is_dir, size: s.size, attr: 0, modified: s.modified }),
            Err(_) => { env.say(&format!("ls: {}: no such file or directory\n", p)); status = 1; }
        }
    }
    show(env, &o, &files);
    let titled = named.len() > 1 || o.has('R');
    let mut queue: Vec<(String, usize)> = dirs.into_iter().rev().map(|d| (d, 0)).collect();
    let mut first = files.is_empty();
    while let Some((d, depth)) = queue.pop() {
        let mut list = entries(env, &d);
        if !o.has('a') { list.retain(|e| !e.name.starts_with('.')); }
        if titled { env.say(&format!("{}{}:\n", if first { "" } else { "\n" }, d)); }
        first = false;
        show(env, &o, &list);
        if o.has('R') && depth < DEPTH_MAX {
            for e in list.iter().rev().filter(|e| e.is_dir) { queue.push((path::join(&d, &e.name), depth + 1)); }
        }
    }
    Ok(status)
}

fn remove_tree(env: &mut Env, p: &str, depth: usize) -> Result<(), String> {
    if depth > DEPTH_MAX { return Err(format!("{}: too deep", p)); }
    let at = env.abs(p);
    if is_dir(env, p) {
        for e in entries(env, p) { remove_tree(env, &path::join(p, &e.name), depth + 1)?; }
        env.fs.remove_dir(&at).map_err(|e| format!("{}: {}", p, crate::why(e)))
    } else {
        env.fs.remove_file(&at).map_err(|e| format!("{}: {}", p, crate::why(e)))
    }
}

pub fn rm(env: &mut Env, args: &[String]) -> Res {
    let o = Opts::parse(args, "rRfv", "")?;
    if o.rest.is_empty() { return if o.has('f') { Ok(0) } else { Err(String::from("usage: rm [-rfv] file...")) }; }
    let mut status = 0;
    for p in globs(env, &o.rest) {
        let at = env.abs(&p);
        let cwd = env.abs(".");
        let why = match env.fs.stat(&at) {
            Err(_) => if o.has('f') { continue } else { format!("{}: no such file or directory", p) },
            Ok(_) if at == "/" || path::is_inside(&cwd, &at) => format!("{}: refusing to remove the root or the current directory", p),
            Ok(s) if s.is_dir && !(o.has('r') || o.has('R')) => format!("{}: is a directory (use -r)", p),
            Ok(_) => match remove_tree(env, &p, 0) {
                Ok(()) => { if o.has('v') { env.say(&format!("removed {}\n", p)); } continue; }
                Err(why) => why,
            },
        };
        env.say(&format!("rm: {}\n", why));
        status = 1;
    }
    Ok(status)
}

fn copy_file(env: &mut Env, from: &str, to: &str) -> Result<(), String> {
    let (a, b) = (env.abs(from), env.abs(to));
    if path::eq_ci(&a, &b) { return Err(format!("{} and {} are the same file", from, to)); }
    let input = env.fs.open(&a, OpenMode::Read).map_err(|e| format!("{}: {}", from, crate::why(e)))?;
    let out = match env.fs.open(&b, OpenMode::Truncate) { Ok(f) => f, Err(e) => { let _ = env.fs.close(input); return Err(format!("{}: {}", to, crate::why(e))); } };
    let mut buf = alloc::vec![0u8; 64 * 1024];
    let r = loop {
        match env.fs.read(input, &mut buf) {
            Ok(0) => break Ok(()),
            Ok(n) => {
                let mut off = 0;
                while off < n { match env.fs.write(out, &buf[off..n]) { Ok(w) if w > 0 => off += w, _ => break } }
                if off < n { break Err(format!("{}: write failed (disk full?)", to)); }
            }
            Err(e) => break Err(format!("{}: {}", from, crate::why(e))),
        }
    };
    let _ = env.fs.close(input);
    env.fs.close(out).map_err(|e| format!("{}: {}", to, crate::why(e)))?;
    r
}

fn copy_tree(env: &mut Env, from: &str, to: &str, depth: usize) -> Result<(), String> {
    if depth > DEPTH_MAX { return Err(format!("{}: too deep", from)); }
    if !is_dir(env, from) { return copy_file(env, from, to); }
    if !is_dir(env, to) { let at = env.abs(to); env.fs.create_dir(&at).map_err(|e| format!("{}: {}", to, crate::why(e)))?; }
    for e in entries(env, from) { copy_tree(env, &path::join(from, &e.name), &path::join(to, &e.name), depth + 1)?; }
    Ok(())
}

/// (sources, destination, destination is a directory)
fn sources(env: &mut Env, rest: &[String], usage: &str) -> Result<(Vec<String>, String, bool), String> {
    if rest.len() < 2 { return Err(String::from(usage)); }
    let dest = rest[rest.len() - 1].clone();
    let from = globs(env, &rest[..rest.len() - 1]);
    let into = is_dir(env, &dest) && !(rest.len() == 2 && path::eq_ci(&env.abs(&rest[0]), &env.abs(&dest)));
    if from.len() > 1 && !into { return Err(format!("{}: not a directory", dest)); }
    Ok((from, dest, into))
}

pub fn cp(env: &mut Env, args: &[String]) -> Res {
    let o = Opts::parse(args, "rRv", "")?;
    let (from, dest, into) = sources(env, &o.rest, "usage: cp [-rv] from... to")?;
    let mut status = 0;
    for f in from {
        let a = env.abs(&f);
        let to = if into { path::join(&dest, path::base_of(&a)) } else { dest.clone() };
        let r = if env.fs.stat(&a).is_err() { Err(format!("{}: no such file or directory", f)) }
            else if is_dir(env, &f) && !(o.has('r') || o.has('R')) { Err(format!("{}: is a directory (use -r)", f)) }
            else if is_dir(env, &f) && path::is_inside(&env.abs(&to), &a) { Err(format!("{}: cannot copy a directory into itself", f)) }
            else { copy_tree(env, &f, &to, 0) };
        match r { Ok(()) => if o.has('v') { env.say(&format!("{} -> {}\n", f, to)); }, Err(why) => { env.say(&format!("cp: {}\n", why)); status = 1; } }
    }
    Ok(status)
}

pub fn mv(env: &mut Env, args: &[String]) -> Res {
    let o = Opts::parse(args, "fv", "")?;
    let (from, dest, into) = sources(env, &o.rest, "usage: mv [-v] from... to")?;
    let mut status = 0;
    for f in from {
        let a = env.abs(&f);
        let to = if into { path::join(&dest, path::base_of(&a)) } else { dest.clone() };
        let b = env.abs(&to);
        let r = if env.fs.stat(&a).is_err() { Err(format!("{}: no such file or directory", f)) }
            else if a == b { Err(format!("{} and {} are the same file", f, to)) }
            else if path::eq_ci(&a, &b) {
                // only the letter case changes: through another name (the firmware reports success for one step and changes nothing)
                let tmp = format!("{}.mv~", a);
                env.fs.rename(&a, &tmp).and_then(|()| env.fs.rename(&tmp, &b)).map_err(|e| format!("{}: {}", f, crate::why(e)))
            }
            else if path::is_inside(&b, &a) { Err(format!("{}: cannot move a directory into itself", f)) }
            else if is_dir(env, &to) { Err(format!("{}: already exists", to)) }
            else {
                if exists_file(env, &to) && !is_dir(env, &f) { let _ = env.fs.remove_file(&b); }
                // not every firmware renames across directories: fall back to copy and remove
                match env.fs.rename(&a, &b) { Ok(()) => Ok(()), Err(_) => copy_tree(env, &f, &to, 0).and_then(|()| remove_tree(env, &f, 0)) }
            };
        match r { Ok(()) => if o.has('v') { env.say(&format!("{} -> {}\n", f, to)); }, Err(why) => { env.say(&format!("mv: {}\n", why)); status = 1; } }
    }
    Ok(status)
}

pub fn touch(env: &mut Env, args: &[String]) -> Res {
    let o = Opts::parse(args, "", "")?;
    if o.rest.is_empty() { return Err(String::from("usage: touch file...")); }
    let mut status = 0;
    for p in &o.rest {
        let at = env.abs(p);
        if env.fs.stat(&at).is_ok() { continue; }                   // the firmware stamps times itself
        match env.fs.open(&at, OpenMode::Create).and_then(|fd| env.fs.close(fd)) {
            Ok(()) => {}
            Err(e) => { env.say(&format!("touch: {}: {}\n", p, crate::why(e))); status = 1; }
        }
    }
    Ok(status)
}

fn size_of_tree(env: &mut Env, o: &Opts, p: &str, depth: usize) -> u64 {
    let mut total = 0;
    for e in entries(env, p) {
        if e.is_dir && depth < DEPTH_MAX {
            let sub = path::join(p, &e.name);
            let n = size_of_tree(env, o, &sub, depth + 1);
            if !o.has('s') { size_line(env, o, n, &sub); }
            total += n;
        } else { total += e.size; }
    }
    total
}
/// Sizes are in KiB (rounded up), or human readable with -h.
fn size_line(env: &mut Env, o: &Opts, bytes: u64, p: &str) {
    let s = if o.has('h') { human(bytes) } else { bytes.div_ceil(1024).to_string() };
    env.say(&format!("{}\t{}\n", s, p));
}

pub fn du(env: &mut Env, args: &[String]) -> Res {
    let o = Opts::parse(args, "sh", "")?;
    let named = if o.rest.is_empty() { Vec::from([String::from(".")]) } else { globs(env, &o.rest) };
    let mut status = 0;
    for p in named {
        let at = env.abs(&p);
        match env.fs.stat(&at) {
            Ok(s) => { let n = if s.is_dir { size_of_tree(env, &o, &p, 0) } else { s.size }; size_line(env, &o, n, &p); }
            Err(_) => { env.say(&format!("du: {}: no such file or directory\n", p)); status = 1; }
        }
    }
    Ok(status)
}

struct Query { name: Option<String>, dirs: Option<bool> }

fn walk(env: &mut Env, q: &Query, p: &str, dir: bool, depth: usize) {
    let base = path::base_of(p);
    if q.name.as_deref().is_none_or(|n| wild(n, base)) && q.dirs.is_none_or(|d| d == dir) { env.say(&format!("{}\n", p)); }
    if dir && depth < DEPTH_MAX {
        for e in entries(env, p) { walk(env, q, &path::join(p, &e.name), e.is_dir, depth + 1); }
    }
}

/// find [dir...] [-name PATTERN] [-type f|d]
pub fn find(env: &mut Env, args: &[String]) -> Res {
    let usage = || String::from("usage: find [dir...] [-name pattern] [-type f|d]");
    let (mut roots, mut q) = (Vec::new(), Query { name: None, dirs: None });
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-name" | "-iname" => q.name = Some(it.next().ok_or_else(usage)?.clone()),
            "-type" => q.dirs = Some(match it.next().map(String::as_str) { Some("d") => true, Some("f") => false, _ => return Err(usage()) }),
            s if s.starts_with('-') => return Err(usage()),
            _ => roots.push(a.clone()),
        }
    }
    if roots.is_empty() { roots.push(String::from(".")); }
    let mut status = 0;
    for r in roots {
        let at = env.abs(&r);
        match env.fs.stat(&at) {
            Ok(s) => walk(env, &q, &r, s.is_dir, 0),
            Err(_) => { env.say(&format!("find: {}: no such file or directory\n", r)); status = 1; }
        }
    }
    Ok(status)
}

pub fn pwd(env: &mut Env, _: &[String]) -> Res { let d = env.fs.cwd(); env.say(&format!("{}\n", d)); Ok(0) }

pub fn which(env: &mut Env, args: &[String]) -> Res {
    if args.is_empty() { return Err(String::from("usage: which program...")); }
    let mut status = 0;
    for a in args {
        let found = [format!("/bin/{}", a), format!("/bin/{}.efi", a)].into_iter().find(|p| exists_file(env, p));
        match found { Some(p) => env.say(&format!("{}\n", p)), None => status = 1 }
    }
    Ok(status)
}

pub fn tee(env: &mut Env, args: &[String]) -> Res {
    let o = Opts::parse(args, "a", "")?;
    let data = env.stdin.ok_or_else(|| String::from("nothing is piped in"))?;
    let mut status = 0;
    for p in &o.rest {
        for p in glob(env, p) {
            let at = env.abs(&p);
            let mut all = if o.has('a') { nova_fs::read_file(env.fs, &at, FILE_MAX).unwrap_or_default() } else { Vec::new() };
            all.extend_from_slice(data);
            if let Err(e) = nova_fs::write_file(env.fs, &at, &all) { env.say(&format!("tee: {}: {}\n", p, crate::why(e))); status = 1; }
        }
    }
    env.out.extend_from_slice(data);
    Ok(status)
}

pub fn basename(env: &mut Env, args: &[String]) -> Res {
    let p = args.first().ok_or_else(|| String::from("usage: basename path [suffix]"))?;
    let mut b = path::base_of(p.trim_end_matches('/'));
    if let Some(s) = args.get(1) { if b.len() > s.len() { b = b.strip_suffix(s.as_str()).unwrap_or(b); } }
    env.say(&format!("{}\n", if b.is_empty() { "/" } else { b }));
    Ok(0)
}

pub fn dirname(env: &mut Env, args: &[String]) -> Res {
    let p = args.first().ok_or_else(|| String::from("usage: dirname path"))?;
    let t = p.trim_end_matches('/');
    let d = match t.rfind('/') { Some(0) => "/", Some(i) => &t[..i], None => if t.is_empty() { "/" } else { "." } };
    env.say(&format!("{}\n", d));
    Ok(0)
}

pub fn mkdir(env: &mut Env, args: &[String]) -> Res {
    let o = Opts::parse(args, "p", "")?;
    if o.rest.is_empty() { return Err(String::from("usage: mkdir [-p] directory...")); }
    let mut status = 0;
    for p in &o.rest {
        let at = env.abs(p);
        let mut r = Ok(());
        if o.has('p') {
            let mut cur = String::from("/");
            for part in at.split('/').filter(|c| !c.is_empty()) {
                cur = path::join(&cur, part);
                if !is_dir(env, &cur) { r = env.fs.create_dir(&cur); if r.is_err() { break; } }
            }
        } else { r = env.fs.create_dir(&at); }
        if let Err(e) = r { env.say(&format!("mkdir: {}: {}\n", p, crate::why(e))); status = 1; }
    }
    Ok(status)
}

pub fn rmdir(env: &mut Env, args: &[String]) -> Res {
    if args.is_empty() { return Err(String::from("usage: rmdir directory...")); }
    let mut status = 0;
    for p in globs(env, args) {
        let at = env.abs(&p);
        let r = if !is_dir(env, &p) { Err(String::from("not a directory")) } else { env.fs.remove_dir(&at).map_err(|e| format!("{}", crate::why(e))) };
        if let Err(why) = r { env.say(&format!("rmdir: {}: {}\n", p, why)); status = 1; }
    }
    Ok(status)
}

/// Are two files the same? Says where they first differ.
pub fn cmp(env: &mut Env, args: &[String]) -> Res {
    if args.len() != 2 { return Err(String::from("usage: cmp file1 file2")); }
    let mut open = Vec::new();
    for p in args {
        let at = env.abs(p);
        open.push(env.fs.open(&at, OpenMode::Read).map_err(|_| format!("{}: no such file", p))?);
    }
    let (mut a, mut b) = (alloc::vec![0u8; 64 * 1024], alloc::vec![0u8; 64 * 1024]);
    let (mut byte, mut line) = (0u64, 1u64);
    let fill = |env: &mut Env, fd, buf: &mut [u8]| { let mut n = 0; while n < buf.len() { match env.fs.read(fd, &mut buf[n..]) { Ok(k) if k > 0 => n += k, _ => break } } n };
    let status = loop {
        let (n, m) = (fill(env, open[0], &mut a), fill(env, open[1], &mut b));
        if let Some(i) = (0..n.min(m)).find(|&i| a[i] != b[i]) {
            line += a[..i].iter().filter(|&&c| c == b'\n').count() as u64;
            env.say(&format!("{} {} differ: byte {}, line {}\n", args[0], args[1], byte + i as u64 + 1, line));
            break 1;
        }
        if n != m { env.say(&format!("cmp: end of file on {}\n", args[usize::from(m < n)])); break 1; }
        if n == 0 { break 0; }
        byte += n as u64;
        line += a[..n].iter().filter(|&&c| c == b'\n').count() as u64;
    };
    for fd in open { let _ = env.fs.close(fd); }
    Ok(status)
}
