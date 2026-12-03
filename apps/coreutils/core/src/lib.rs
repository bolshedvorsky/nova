//! Nova's Unix utilities. Every command is `run(name, args, env)`: files go through `nova_fs::Fs`, input is the piped text,
//! output is collected in `env.out`. Exit status 0 = success, 1 = failure (grep: nothing matched), 2 = wrong usage.
//! Paths accept `*` and `?` in the last component (the shell passes them through unchanged).
#![cfg_attr(not(test), no_std)]
extern crate alloc;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use nova_fs::{path, Fs, OpenMode};

mod files;
pub mod pattern;
mod text;

/// Largest file a utility reads into memory.
const FILE_MAX: usize = 64 << 20;
const LIST_MAX: usize = 4096;
const DEPTH_MAX: usize = 32;

pub struct Env<'a> {
    pub fs: &'a mut dyn Fs,
    pub stdin: Option<&'a [u8]>,
    pub out: Vec<u8>,
    /// The output goes to a pipe or a file (`ls` then prints one name per line).
    pub piped_out: bool,
}

impl Env<'_> {
    pub fn say(&mut self, s: &str) { self.out.extend_from_slice(s.as_bytes()); }
    pub fn line(&mut self, s: &[u8]) { self.out.extend_from_slice(s); self.out.push(b'\n'); }
    pub fn abs(&self, p: &str) -> String { path::resolve(&self.fs.cwd(), p) }
}

/// Command line options: single letters (`-la`), the values of the letters in `with_value` (`-n 5`, `-n5`), and the rest.
pub struct Opts { flags: Vec<char>, values: Vec<(char, String)>, pub rest: Vec<String> }

impl Opts {
    pub fn parse(args: &[String], flags: &str, with_value: &str) -> Result<Opts, String> {
        let mut o = Opts { flags: Vec::new(), values: Vec::new(), rest: Vec::new() };
        let mut it = args.iter();
        let mut done = false;
        while let Some(a) = it.next() {
            if done || a.len() < 2 || !a.starts_with('-') { o.rest.push(a.clone()); continue; }
            if a == "--" { done = true; continue; }
            for (i, c) in a.char_indices().skip(1) {
                if with_value.contains(c) {
                    let tail = &a[i + c.len_utf8()..];
                    let v = if tail.is_empty() { it.next().cloned().ok_or_else(|| format!("option -{} needs a value", c))? } else { tail.to_string() };
                    o.values.push((c, v));
                    break;
                }
                if !flags.contains(c) { return Err(format!("unknown option -{}", c)); }
                o.flags.push(c);
            }
        }
        Ok(o)
    }
    pub fn has(&self, c: char) -> bool { self.flags.contains(&c) }
    pub fn value(&self, c: char) -> Option<&str> { self.values.iter().rev().find(|v| v.0 == c).map(|v| v.1.as_str()) }
}

/// An error of the file system in words.
pub fn why(e: nova_fs::FsError) -> &'static str {
    use nova_fs::FsError::*;
    match e {
        NotFound => "no such file or directory", Exists => "already exists", NotEmpty => "directory not empty", NotDir => "not a directory",
        IsDir => "is a directory", Denied => "permission denied", NoSpace => "no space left", Invalid => "invalid argument",
        TooLong => "name too long", Io => "input/output error", Unsupported => "not supported",
    }
}

/// Does `name` match a pattern of `*` and `?` (case-insensitive, like the volume)?
pub fn wild(pat: &str, name: &str) -> bool {
    let (p, n): (Vec<char>, Vec<char>) = (pat.to_lowercase().chars().collect(), name.to_lowercase().chars().collect());
    let (mut i, mut j, mut star) = (0, 0, None);
    while j < n.len() {
        if i < p.len() && (p[i] == '?' || (p[i] != '*' && p[i] == n[j])) { i += 1; j += 1; }
        else if i < p.len() && p[i] == '*' { star = Some((i, j)); i += 1; }
        else if let Some((si, sj)) = star { i = si + 1; j = sj + 1; star = Some((si, sj + 1)); }
        else { return false; }
    }
    p[i..].iter().all(|&c| c == '*')
}

/// Expand a wildcard argument into the matching paths (sorted); anything else, or no match, stays as typed.
pub fn glob(env: &mut Env, arg: &str) -> Vec<String> {
    let (dir, pat) = match arg.rfind(['/', '\\']) { Some(i) => (&arg[..=i], &arg[i + 1..]), None => ("", arg) };
    if !pat.contains(['*', '?']) { return Vec::from([arg.to_string()]); }
    let at = env.abs(if dir.is_empty() { "." } else { dir });
    let mut found: Vec<String> = env.fs.list(&at, LIST_MAX).unwrap_or_default().into_iter()
        .filter(|e| wild(pat, &e.name) && (!e.name.starts_with('.') || pat.starts_with('.')))
        .map(|e| format!("{}{}", dir, e.name)).collect();
    found.sort_by(|a, b| path::cmp_ci(a, b));
    if found.is_empty() { found.push(arg.to_string()); }
    found
}
pub fn globs(env: &mut Env, args: &[String]) -> Vec<String> { args.iter().flat_map(|a| glob(env, a)).collect() }

/// The inputs of a filter: the named files, or the piped text when none is named ("-" also means the piped text).
pub fn inputs(env: &mut Env, name: &str, files: &[String], status: &mut i32) -> Vec<(String, Vec<u8>)> {
    let files = globs(env, files);
    let mut out = Vec::new();
    if files.is_empty() {
        match env.stdin {
            Some(d) => out.push((String::new(), d.to_vec())),
            None => { env.say(&format!("{}: name a file, or pipe something in\n", name)); *status = 2; }
        }
    }
    for f in files {
        if f == "-" { out.push((f, env.stdin.unwrap_or(&[]).to_vec())); continue; }
        let at = env.abs(&f);
        match env.fs.stat(&at) {
            Ok(s) if s.is_dir => { env.say(&format!("{}: {}: is a directory\n", name, f)); *status = 1; }
            Ok(s) if s.size > FILE_MAX as u64 => { env.say(&format!("{}: {}: too large\n", name, f)); *status = 1; }
            Ok(_) => match nova_fs::read_file(env.fs, &at, FILE_MAX) {
                Ok(d) => out.push((f, d)),
                Err(e) => { env.say(&format!("{}: {}: {}\n", name, f, crate::why(e))); *status = 1; }
            },
            Err(_) => { env.say(&format!("{}: {}: no such file\n", name, f)); *status = 1; }
        }
    }
    out
}

/// Lines without their endings; a final newline does not make an empty last line.
pub fn lines(d: &[u8]) -> Vec<&[u8]> {
    let mut v: Vec<&[u8]> = d.split(|&c| c == b'\n').map(|l| l.strip_suffix(b"\r").unwrap_or(l)).collect();
    if d.is_empty() || d.ends_with(b"\n") { v.pop(); }
    v
}

pub fn exists_file(env: &mut Env, p: &str) -> bool { let at = env.abs(p); env.fs.open(&at, OpenMode::Read).map(|fd| env.fs.close(fd)).is_ok() }

/// Every utility, as installed in /bin.
pub const NAMES: [&str; 30] = ["basename", "cat", "cmp", "cp", "cut", "dirname", "du", "find", "grep", "head", "ls", "mkdir", "mv", "nl", "pwd",
    "rev", "rm", "rmdir", "seq", "sleep", "sort", "tail", "tee", "touch", "tr", "uname", "uniq", "wc", "which", "xxd"];

/// Run one utility.
pub fn run(name: &str, args: &[String], env: &mut Env) -> i32 {
    let r = match name {
        "cat" => text::cat(env, args), "mkdir" => files::mkdir(env, args), "rmdir" => files::rmdir(env, args),
        "cmp" => files::cmp(env, args), "xxd" => text::xxd(env, args),
        "ls" => files::ls(env, args), "rm" => files::rm(env, args), "cp" => files::cp(env, args), "mv" => files::mv(env, args),
        "touch" => files::touch(env, args), "du" => files::du(env, args), "find" => files::find(env, args),
        "pwd" => files::pwd(env, args), "which" => files::which(env, args), "tee" => files::tee(env, args),
        "head" => text::head(env, args), "tail" => text::tail(env, args), "grep" => text::grep(env, args),
        "wc" => text::wc(env, args), "sort" => text::sort(env, args), "uniq" => text::uniq(env, args),
        "cut" => text::cut(env, args), "tr" => text::tr(env, args), "nl" => text::nl(env, args), "rev" => text::rev(env, args),
        "basename" => files::basename(env, args), "dirname" => files::dirname(env, args), "seq" => text::seq(env, args),
        "sleep" => text::sleep(env, args), "uname" => text::uname(env, args),
        _ => Err(String::from("unknown utility")),
    };
    r.unwrap_or_else(|why| { env.say(&format!("{}: {}\n", name, why)); 2 })
}

#[cfg(test)]
mod tests;
