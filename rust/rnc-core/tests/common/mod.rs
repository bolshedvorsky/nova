//! Shared test harness: real temp directories behind `StdFs`, the fake screen and scripted keys of `MemPlatform`, and a
//! fake program launcher that leaves a trace in a log (the Rust twin of tests/host_nc.c + tests/run_nc_tests.sh).
#![allow(dead_code)]
use nova_fs::std_fs::StdFs;
use nova_fs::{path, Result, Spawn};
use nova_tui::testing::MemPlatform;
use nova_tui::Console;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The virtual project directory. Its length matches a real /private/tmp/novanc.XXXXXX/proj (31 characters), so the
/// panel titles line up with the golden files of the C tests, which show it as "~".
pub const VROOT: &str = "/private/tmp/novanc.XXXXXX/proj";

static COUNTER: AtomicUsize = AtomicUsize::new(0);

pub fn temp_dir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("rnc-test-{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::SeqCst)));
    fs::create_dir_all(&d).unwrap();
    d
}

/// The fake programs: records what rnc started, like the scripts the C test puts on the PATH.
#[derive(Default)]
pub struct FakeSpawn { pub log: Vec<String>, pub prefix: String, pub exit_of_run: i32, pub fail: bool, pub cwds: Vec<String> }

impl Spawn for FakeSpawn {
    fn spawn(&mut self, program: &str, args: &[&str], cwd: &str) -> Result<i32> {
        if self.fail { return Err(nova_fs::FsError::NotFound); }
        self.cwds.push(cwd.to_string());
        let base = path::base_of(program);
        if base == "edit" {
            let a = args.first().copied().unwrap_or("");
            self.log.push(format!("edit {}", a.strip_prefix(self.prefix.as_str()).unwrap_or(a)));
        } else {
            self.log.push(format!("{} ran, cwd ends with {}", base, path::base_of(cwd)));
        }
        Ok(0)
    }
    fn command(&mut self, line: &str, cwd: &str) -> Result<i32> {
        self.cwds.push(cwd.to_string());
        self.log.push(line.to_string());
        Ok(if line.starts_with("run ") { 5 } else { 0 })
    }
}

fn put(root: &Path, name: &str, text: &str) {
    let p = root.join(name);
    fs::write(p, text).unwrap();
}

/// The fixtures of tests/host_nc.c.
pub fn fixtures(root: &Path) {
    put(root, "hello.c", "int main() {\n    prints(\"Hello!\\n\");\n    return 7;\n}\n");
    put(root, "fib.c", "int fib(int n) { if (n<2) return n; return fib(n-1)+fib(n-2); }\nint main() { print(fib(10)); return 0; }\n");
    put(root, "notes.txt", "line one\nline two\n");
    put(root, "alpha.txt", "a\n"); put(root, "Zeta.txt", "zz\n"); put(root, "Report.TXT", "report\n");
    fs::create_dir(root.join("src")).unwrap(); put(root, "src/a.c", "int main() { return 3; }\n"); put(root, "src/notes.txt", "other notes\n");
    fs::create_dir(root.join("src/deep")).unwrap(); put(root, "src/deep/b.txt", "bbb\n");
    fs::create_dir(root.join("emptydir")).unwrap();
    let long: String = (1..=100).map(|i| format!("row {}\n", i)).collect();     // more than fits on a screen
    put(root, "long.txt", &long);
    fs::write(root.join("huge.bin"), vec![b'x'; 300 * 1024]).unwrap();         // bigger than the 256 KB nc views or edits
    // (the same bytes as the C fixture: the file only has to exist and be 78 bytes long)
    put(root, "tool.efi", "#!/bin/sh\necho \"tool.efi ran, cwd ends with $(basename \"$(pwd)\")\" >> \"$NCLOG\"\n");
}

pub struct Session {
    pub out: String,
    pub log: Vec<String>,
    pub root: PathBuf,        // the real directory behind VROOT
    pub base: PathBuf,        // the real directory behind "/"
    pub cwds: Vec<String>,
    pub rescans: usize,
    pub restored: usize,
    pub exit: i32,
    pub fb_blank: bool,
    pub blits: usize,
    pub text_row0: String,
}

pub struct Options { pub no_dir_rename: bool, pub start: Option<String>, pub cols_px: (u32, u32), pub scale: u32, pub fixtures: bool,
                     pub fail_spawn: bool, pub text_only: Option<(usize, usize)>, pub extra: Option<fn(&Path)> }
impl Default for Options {
    fn default() -> Self { Options { no_dir_rename: false, start: None, cols_px: (1200, 540), scale: 2, fixtures: true, fail_spawn: false, text_only: None, extra: None } }
}

/// One scripted session: a fresh tree, a 100x30 fake screen, the key script; returns what the program printed.
pub fn session(keys: &str, opts: Options) -> Session {
    let base = temp_dir();
    let root = base.join(VROOT.trim_start_matches('/'));
    fs::create_dir_all(&root).unwrap();
    if opts.fixtures { fixtures(&root); }
    if let Some(f) = opts.extra { f(&root); }
    let mut platform = match opts.text_only { Some((c, r)) => MemPlatform::text_only(c, r), None => MemPlatform::new(opts.cols_px.0, opts.cols_px.1) }.with_script(keys);
    platform.substitute = VROOT.to_string();
    let mut con = if opts.text_only.is_some() { Console::new(platform) } else { Console::with_scale(platform, opts.scale) };
    let mut vfs = StdFs::new(&base, VROOT);
    vfs.no_dir_rename = opts.no_dir_rename;
    let mut sp = FakeSpawn { prefix: VROOT.to_string(), fail: opts.fail_spawn, ..Default::default() };
    let mut args = vec!["rnc".to_string()];
    if let Some(s) = opts.start { args.push(s); }
    let exit = rnc_core::run(&mut con, &mut vfs, &mut sp, &args);
    con.close();                       // what the rnc program does at the end
    let restored = con.platform().restored;
    let out = con.platform().out.clone();
    let fb_blank = con.platform().fb.iter().all(|&p| p == 0);
    let blits = con.platform().blits.len();
    let text_row0: String = con.platform().text_screen.first().map(|r| r.iter().map(|c| c.0).collect()).unwrap_or_default();
    drop(con);
    Session { out, log: sp.log, root, base, cwds: sp.cwds, rescans: vfs.rescans, restored, exit, fb_blank, blits, text_row0 }
}

/// `find . | sort` with sizes, like the shell script: directories end in '/', files show their size.
pub fn tree(root: &Path) -> String {
    fn walk(dir: &Path, rel: &str, out: &mut Vec<String>) {
        for e in fs::read_dir(dir).unwrap().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let r = format!("{}/{}", rel, name);
            if e.path().is_dir() { out.push(format!("{}/", r)); walk(&e.path(), &r, out); }
            else { out.push(format!("{} {}", r, e.metadata().unwrap().len())); }
        }
    }
    let mut v = vec!["./".to_string()];
    walk(root, ".", &mut v);
    v.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
    let mut s = String::new();
    for l in v { s.push_str(&l); s.push('\n'); }
    s
}

pub fn dn(n: usize) -> String { "<down>".repeat(n) }
pub const BS: &str = "<bs><bs><bs><bs><bs><bs><bs><bs><bs><bs><bs><bs><bs><bs><bs><bs><bs><bs><bs><bs>";
pub fn bs_300() -> String { "<bs>".repeat(300) }
pub fn bs_n(n: usize) -> String { "<bs>".repeat(n) }

pub fn read(root: &Path, name: &str) -> String { fs::read_to_string(root.join(name)).unwrap_or_default() }
pub fn exists(root: &Path, name: &str) -> bool { root.join(name).exists() }
