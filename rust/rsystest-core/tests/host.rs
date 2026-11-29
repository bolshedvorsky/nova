//! The conformance test on the host: real temp directory behind `StdFs`, and a fake kernel that behaves like the services
//! protocol (shell variables, `echo`/`type`, spawn of a sample program that prints its argv, a log ring).
use nova_fs::args::parse_args;
use nova_fs::std_fs::StdFs;
use rsystest_core::{run_all, Config, LogRec, Output, Sys};
use std::collections::BTreeMap;
use std::path::PathBuf;

struct FakeKernel { root: PathBuf, vars: BTreeMap<String, String>, log: Vec<LogRec>, clock: u64, version: u32, hello_status: u64, rescans: usize }

impl FakeKernel {
    fn new(root: PathBuf) -> Self {
        let mut vars = BTreeMap::new();
        vars.insert("PATH".to_string(), "/apps".to_string()); vars.insert("HOME".to_string(), "/".to_string());
        FakeKernel { root, vars, log: Vec::new(), clock: 1000, version: 4, hello_status: 0x2b, rescans: 0 }
    }
}

impl Sys for FakeKernel {
    fn version(&mut self) -> u32 { self.version }
    fn context(&mut self) -> Option<(String, Vec<(String, String)>)> {
        Some(("/".into(), self.vars.iter().map(|(k, v)| (k.clone(), v.clone())).collect()))
    }
    fn run_command(&mut self, line: &str, _cwd: Option<&str>, env: Option<&[u8]>, _capture: bool) -> Option<Output> {
        let ok = |s: String| Some(Output { status: 0, out: s.into_bytes() });
        if let Some(text) = line.strip_prefix("echo ") {
            let mut s = text.to_string();
            if let Some(e) = env {
                for kv in e.split(|&c| c == 0).filter(|x| !x.is_empty()) {
                    let kv = String::from_utf8_lossy(kv).to_string();
                    if let Some((k, v)) = kv.split_once('=') { s = s.replace(&format!("%{}%", k), v); }
                }
            }
            return ok(format!("{}\n", s));
        }
        if let Some(p) = line.strip_prefix("type ") {
            if self.rescans == 0 { return Some(Output { status: 1, out: Vec::new() }); }
            return match std::fs::read(self.root.join(p)) { Ok(b) => Some(Output { status: 0, out: b }), Err(_) => Some(Output { status: 1, out: Vec::new() }) };
        }
        Some(Output { status: 127, out: Vec::new() })
    }
    fn spawn(&mut self, path: &str, cmdline: &str, _capture: bool) -> Result<(u64, Vec<u8>), i32> {
        if path != "/apps/rhello" { return Err(-2); }
        let a = parse_args(cmdline);
        let mut o = format!("Hello from Rust on Nova!\nargc = {}\n", a.len());
        for (i, x) in a.iter().enumerate() { o += &format!("  argv[{}] = {:?}\n", i, x); }
        Ok((self.hello_status, o.into_bytes()))
    }
    fn shell_getcwd(&mut self) -> Option<String> { Some("/".into()) }
    fn shell_getenv(&mut self, n: &str) -> Option<String> { self.vars.get(n).cloned() }
    fn shell_setenv(&mut self, n: &str, v: Option<&str>) -> i32 {
        match v { Some(v) if !v.is_empty() => { self.vars.insert(n.into(), v.into()); } _ => { self.vars.remove(n); } }
        0
    }
    fn shell_environ(&mut self) -> Vec<(String, String)> { self.vars.iter().map(|(k, v)| (k.clone(), v.clone())).collect() }
    fn disk_rescan(&mut self) { self.rescans += 1; }
    fn ms(&mut self) -> u64 { self.clock += 3; self.clock }
    fn pointer(&mut self) -> Option<(u32, u32, u32)> { Some((100, 32767, 1)) }
    fn log_write(&mut self, _f: &str, level: i32, msg: &str) -> i32 {
        if !(0..=5).contains(&level) { return -22; }
        let seq = self.log.len() as u64; self.log.push(LogRec { seq, level: level as u8, text: msg.into() }); 0
    }
    fn log_read(&mut self, cursor: u64, max: usize) -> Option<(Vec<LogRec>, u64)> {
        let v: Vec<LogRec> = self.log.iter().filter(|r| r.seq >= cursor).take(max).cloned().collect();
        let next = v.last().map(|r| r.seq + 1).unwrap_or(cursor);
        Some((v, next))
    }
    fn log_get_level(&mut self, f: &str) -> i32 { if f == "app" { 3 } else { -22 } }
    fn log_facility(&mut self, i: u32) -> Option<String> { if i == 0 { Some("kernel".into()) } else { None } }
}

static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn temp() -> PathBuf {
    let d = std::env::temp_dir().join(format!("rsystest-{}-{}", std::process::id(), COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn run(k: &mut FakeKernel) -> (usize, String) {
    let mut fs = StdFs::new(&k.root.clone(), "/");
    let mut out = String::new();
    let st = run_all(k, &mut fs, &Config::default(), &mut |s| out.push_str(s));
    (st, out)
}

#[test]
fn all_groups_pass_on_the_host() {
    let root = temp();
    let mut k = FakeKernel::new(root.clone());
    let (st, out) = run(&mut k);
    println!("{}", out);
    assert_eq!(st, 0, "{}", out);
    assert!(out.contains("ALL PASSED"), "{}", out);
    assert!(!out.contains("FAIL"));
    for g in ["allocator", "formatting", "collections", "argv parsing", "services: spawn", "kernel log", "files: 300 KB file"] {
        assert!(out.lines().any(|l| l.starts_with("PASS ") && l.contains(g)), "missing group {}: {}", g, out);
    }
    // the scratch directory is gone again, and a second run (as the owner does on the VM) passes as well
    assert!(!root.join("rtest_d").exists());
    let (st2, out2) = run(&mut k);
    assert_eq!(st2, 0, "{}", out2);
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn failures_are_reported_with_lines_and_exit_status_1() {
    let root = temp();
    let mut k = FakeKernel::new(root.clone());
    k.hello_status = 7;                          // the sample program "exits" with the wrong status
    k.version = 3;                               // and the kernel is too old for the log service
    let (st, out) = run(&mut k);
    assert_eq!(st, 1);
    assert!(out.contains("    FAIL line "), "{}", out);
    assert!(out.contains("FAIL services: spawn") && out.contains("FAIL services: context, cwd, environment"), "{}", out);
    assert!(out.trim_end().ends_with("FAILED"), "{}", out);
    std::fs::remove_dir_all(&root).ok();
}
