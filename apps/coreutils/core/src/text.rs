//! Filters and small tools: head tail grep wc sort uniq cut tr nl rev seq sleep uname.
use crate::pattern::Pattern;
use crate::{globs, inputs, lines, Env, Opts};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

type Res = Result<i32, String>;

fn number(s: &str) -> Result<usize, String> { s.parse().map_err(|_| format!("not a number: {}", s)) }

/// `-5` means `-n 5`.
fn count_args(args: &[String]) -> Vec<String> {
    args.iter().map(|a| match a.strip_prefix('-') { Some(d) if !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()) => format!("-n{}", d), _ => a.clone() }).collect()
}

fn ends(env: &mut Env, args: &[String], name: &str, from_end: bool) -> Res {
    let o = Opts::parse(&count_args(args), "", "n")?;
    let n = number(o.value('n').unwrap_or("10"))?;
    let mut status = 0;
    let all = inputs(env, name, &o.rest, &mut status);
    let many = all.len() > 1;
    for (i, (file, d)) in all.iter().enumerate() {
        if many { env.say(&format!("{}==> {} <==\n", if i > 0 { "\n" } else { "" }, file)); }
        let l = lines(d);
        let part = if from_end { &l[l.len() - n.min(l.len())..] } else { &l[..n.min(l.len())] };
        for x in part { env.line(x); }
    }
    Ok(status)
}
pub fn head(env: &mut Env, args: &[String]) -> Res { ends(env, args, "head", false) }
pub fn tail(env: &mut Env, args: &[String]) -> Res { ends(env, args, "tail", true) }

/// Every file below the directories named (for grep -r).
fn all_below(env: &mut Env, p: &str, depth: usize, out: &mut Vec<String>) {
    let at = env.abs(p);
    if !env.fs.stat(&at).is_ok_and(|s| s.is_dir) { out.push(p.to_string()); return; }
    if depth >= crate::DEPTH_MAX { return; }
    let mut v = env.fs.list(&at, crate::LIST_MAX).unwrap_or_default();
    v.sort_by(|a, b| nova_fs::path::cmp_ci(&a.name, &b.name));
    for e in v { all_below(env, &nova_fs::path::join(p, &e.name), depth + 1, out); }
}

pub fn grep(env: &mut Env, args: &[String]) -> Res {
    let o = Opts::parse(args, "ivncrlF", "")?;
    let (pat, rest) = o.rest.split_first().ok_or_else(|| String::from("usage: grep [-ivnclrF] pattern [file...]"))?;
    let pat = Pattern::new(pat, o.has('F'), o.has('i'));
    let mut files = rest.to_vec();
    if o.has('r') {
        if files.is_empty() { files.push(String::from(".")); }
        let mut below = Vec::new();
        for f in globs(env, &files) { all_below(env, &f, 0, &mut below); }
        if below.is_empty() { return Ok(1); }
        files = below;
    }
    let mut status = 0;
    let all = inputs(env, "grep", &files, &mut status);
    let named = all.len() > 1 || o.has('r');
    let mut any = false;
    for (file, d) in &all {
        let prefix = if named { format!("{}:", file) } else { String::new() };
        let mut count = 0;
        for (i, l) in lines(d).iter().enumerate() {
            if pat.matches(l) == o.has('v') { continue; }
            count += 1;
            if o.has('c') || o.has('l') { continue; }
            env.say(&prefix);
            if o.has('n') { env.say(&format!("{}:", i + 1)); }
            env.line(l);
        }
        any |= count > 0;
        if o.has('l') { if count > 0 { env.say(&format!("{}\n", file)); } }
        else if o.has('c') { env.say(&format!("{}{}\n", prefix, count)); }
    }
    Ok(if status != 0 { 2 } else if any { 0 } else { 1 })
}

pub fn wc(env: &mut Env, args: &[String]) -> Res {
    let o = Opts::parse(args, "lwc", "")?;
    let every = !(o.has('l') || o.has('w') || o.has('c'));
    let mut status = 0;
    let all = inputs(env, "wc", &o.rest, &mut status);
    let mut total = [0usize; 3];
    let row = |env: &mut Env, n: [usize; 3], name: &str| {
        let mut s = String::new();
        for (c, v) in ['l', 'w', 'c'].into_iter().zip(n) {
            if every || o.has(c) { if !s.is_empty() { s.push(' '); } s.push_str(&if every { format!("{:>7}", v) } else { v.to_string() }); }
        }
        if !name.is_empty() { s.push(' '); s.push_str(name); }
        s.push('\n');
        env.say(&s);
    };
    for (file, d) in &all {
        let n = [d.iter().filter(|&&c| c == b'\n').count(), d.split(|c| c.is_ascii_whitespace()).filter(|w| !w.is_empty()).count(), d.len()];
        for i in 0..3 { total[i] += n[i]; }
        row(env, n, file);
    }
    if all.len() > 1 { row(env, total, "total"); }
    Ok(status)
}

/// The leading integer of a line (0 when there is none), for `sort -n`.
fn leading(l: &[u8]) -> i64 {
    let s: Vec<u8> = l.iter().copied().skip_while(u8::is_ascii_whitespace).collect();
    let (neg, s) = match s.split_first() { Some((b'-', r)) => (true, r), _ => (false, &s[..]) };
    let v = s.iter().take_while(|c| c.is_ascii_digit()).fold(0i64, |a, &c| a.saturating_mul(10).saturating_add((c - b'0') as i64));
    if neg { -v } else { v }
}

pub fn sort(env: &mut Env, args: &[String]) -> Res {
    let o = Opts::parse(args, "rnuf", "")?;
    let mut status = 0;
    let all = inputs(env, "sort", &o.rest, &mut status);
    let mut v: Vec<&[u8]> = all.iter().flat_map(|(_, d)| lines(d)).collect();
    if o.has('n') { v.sort_by(|a, b| leading(a).cmp(&leading(b)).then_with(|| a.cmp(b))); }
    else if o.has('f') { v.sort_by_key(|l| l.to_ascii_lowercase()); }
    else { v.sort(); }
    if o.has('u') { v.dedup(); }
    if o.has('r') { v.reverse(); }
    for l in v { env.line(l); }
    Ok(status)
}

pub fn uniq(env: &mut Env, args: &[String]) -> Res {
    let o = Opts::parse(args, "cdu", "")?;
    let mut status = 0;
    for (_, d) in inputs(env, "uniq", &o.rest, &mut status) {
        let l = lines(&d);
        for group in l.chunk_by(|a, b| a == b) {
            if (o.has('d') && group.len() < 2) || (o.has('u') && group.len() > 1) { continue; }
            if o.has('c') { env.say(&format!("{:>7} ", group.len())); }
            env.line(group[0]);
        }
    }
    Ok(status)
}

/// "1,3-5,7-" as inclusive ranges counted from 1.
fn ranges(s: &str) -> Result<Vec<(usize, usize)>, String> {
    s.split(',').map(|part| {
        let (a, b) = match part.split_once('-') {
            Some((a, b)) => (if a.is_empty() { 1 } else { number(a)? }, if b.is_empty() { usize::MAX } else { number(b)? }),
            None => { let n = number(part)?; (n, n) }
        };
        if a == 0 || b < a { return Err(format!("bad range: {}", part)); }
        Ok((a, b))
    }).collect()
}

pub fn cut(env: &mut Env, args: &[String]) -> Res {
    let o = Opts::parse(args, "", "dfc")?;
    let (spec, chars) = match (o.value('f'), o.value('c')) {
        (Some(f), None) => (ranges(f)?, false),
        (None, Some(c)) => (ranges(c)?, true),
        _ => return Err(String::from("usage: cut -f list [-d char] | -c list  [file...]")),
    };
    let delim = o.value('d').and_then(|d| d.bytes().next()).unwrap_or(b'\t');
    let wanted = |i: usize| spec.iter().any(|&(a, b)| a <= i && i <= b);
    let mut status = 0;
    for (_, d) in inputs(env, "cut", &o.rest, &mut status) {
        for l in lines(&d) {
            let out: Vec<u8> = if chars { l.iter().enumerate().filter(|(i, _)| wanted(i + 1)).map(|(_, &c)| c).collect() }
                else if !l.contains(&delim) { l.to_vec() }
                else { l.split(|&c| c == delim).enumerate().filter(|(i, _)| wanted(i + 1)).map(|(_, f)| f).collect::<Vec<_>>().join(&delim) };
            env.line(&out);
        }
    }
    Ok(status)
}

/// "a-z0-9\n" spelled out.
fn set(s: &str) -> Vec<u8> {
    let mut raw = Vec::new();
    let mut it = s.bytes();
    while let Some(c) = it.next() {
        raw.push(if c == b'\\' { match it.next() { Some(b'n') => b'\n', Some(b't') => b'\t', Some(x) => x, None => c } } else { c });
    }
    let (mut out, mut i) = (Vec::new(), 0);
    while i < raw.len() {
        if i + 2 < raw.len() && raw[i + 1] == b'-' { out.extend(raw[i]..=raw[i + 2]); i += 3; } else { out.push(raw[i]); i += 1; }
    }
    out
}

/// tr SET1 SET2 | tr -d SET1 (piped text only)
pub fn tr(env: &mut Env, args: &[String]) -> Res {
    let o = Opts::parse(args, "d", "")?;
    let need = if o.has('d') { 1 } else { 2 };
    if o.rest.len() != need { return Err(String::from("usage: tr set1 set2 | tr -d set1")); }
    let data = env.stdin.ok_or_else(|| String::from("nothing is piped in"))?;
    let from = set(&o.rest[0]);
    if o.has('d') { env.out.extend(data.iter().copied().filter(|c| !from.contains(c))); return Ok(0); }
    let to = set(&o.rest[1]);
    env.out.extend(data.iter().map(|&c| match from.iter().position(|&f| f == c) {
        Some(i) => to.get(i).or(to.last()).copied().unwrap_or(c),
        None => c,
    }));
    Ok(0)
}

pub fn nl(env: &mut Env, args: &[String]) -> Res {
    let mut status = 0;
    let mut n = 0;
    for (_, d) in inputs(env, "nl", args, &mut status) {
        for l in lines(&d) { n += 1; env.say(&format!("{:>6}\t", n)); env.line(l); }
    }
    Ok(status)
}

pub fn rev(env: &mut Env, args: &[String]) -> Res {
    let mut status = 0;
    for (_, d) in inputs(env, "rev", args, &mut status) {
        for l in lines(&d) { let r: String = String::from_utf8_lossy(l).chars().rev().collect(); env.line(r.as_bytes()); }
    }
    Ok(status)
}

/// seq [first [step]] last
pub fn seq(env: &mut Env, args: &[String]) -> Res {
    let v: Vec<i64> = args.iter().map(|a| a.parse().map_err(|_| format!("not a number: {}", a))).collect::<Result<_, _>>()?;
    let (mut i, step, last) = match v[..] { [l] => (1, 1, l), [f, l] => (f, 1, l), [f, s, l] => (f, s, l), _ => return Err(String::from("usage: seq [first [step]] last")) };
    if step == 0 { return Err(String::from("the step cannot be zero")); }
    let mut left = 100_000;
    while (step > 0 && i <= last) || (step < 0 && i >= last) {
        if left == 0 { return Err(String::from("more than 100000 numbers")); }
        left -= 1;
        env.say(&format!("{}\n", i));
        i = match i.checked_add(step) { Some(n) => n, None => break };
    }
    Ok(0)
}

/// The waiting itself needs the firmware: the program does it; here only the argument is checked.
pub fn sleep(_: &mut Env, args: &[String]) -> Res { number(args.first().ok_or_else(|| String::from("usage: sleep seconds"))?)?; Ok(0) }

pub fn uname(env: &mut Env, args: &[String]) -> Res {
    let o = Opts::parse(args, "asm", "")?;
    env.say(if o.has('a') { "Nova nova aarch64\n" } else if o.has('m') { "aarch64\n" } else { "Nova\n" });
    Ok(0)
}

pub fn cat(env: &mut Env, args: &[String]) -> Res {
    let o = Opts::parse(args, "n", "")?;
    let mut status = 0;
    let mut n = 0;
    for (_, d) in inputs(env, "cat", &o.rest, &mut status) {
        if o.has('n') { for l in lines(&d) { n += 1; env.say(&format!("{:>6}\t", n)); env.line(l); } }
        else { env.out.extend_from_slice(&d); }
    }
    Ok(status)
}

pub fn xxd(env: &mut Env, args: &[String]) -> Res {
    let mut status = 0;
    for (_, d) in inputs(env, "xxd", args, &mut status) {
        for (row, chunk) in d.chunks(16).enumerate() {
            let mut s = format!("{:08x}:", row * 16);
            for i in 0..16 {
                if i % 2 == 0 { s.push(' '); }
                match chunk.get(i) { Some(b) => s.push_str(&format!("{:02x}", b)), None => s.push_str("  ") }
            }
            s.push_str("  ");
            s.extend(chunk.iter().map(|&c| if (32..127).contains(&c) { c as char } else { '.' }));
            s.push('\n');
            env.say(&s);
        }
    }
    Ok(status)
}
