//! Shared harness: the Rust twin of tests/host_edit.c + run_edit_tests.sh. Every session gets a fresh temp directory with
//! the fixture files, a 100x30 fake screen and a key script, and prints the files it is told about afterwards.
#![allow(dead_code)]
use nova_fs::std_fs::StdFs;
use nova_tui::testing::MemPlatform;
use nova_tui::Console;
use edit_core::{Exit, Style};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

pub fn temp_dir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("edit-test-{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::SeqCst)));
    fs::create_dir_all(&d).unwrap();
    d
}

/// The fixtures of tests/host_edit.c.
pub fn fixtures(root: &Path) {
    let put = |name: &str, text: &str| fs::write(root.join(name), text).unwrap();
    put("hello.c", "int main() {\n    prints(\"Hello!\\n\");\n    return 7;\n}\n");
    put("fib.c", "int fib(int n) { if (n<2) return n; return fib(n-1)+fib(n-2); }\nint main() { print(fib(10)); return 0; }\n");
    put("notes.txt", "line one\nline two\n");
    fs::create_dir(root.join("src")).unwrap();
    put("src/a.c", "int main() { return 3; }\n");
    put("long.txt", &(1..=100).map(|i| format!("row {}\n", i)).collect::<String>());      // more than fits on a screen
    fs::write(root.join("huge.bin"), vec![b'x'; 300 * 1024]).unwrap();                    // bigger than the 256 KB limit
}

/// Real path of a name, matched case-insensitively (the host may not be).
fn real(root: &Path, name: &str) -> PathBuf {
    let mut cur = root.to_path_buf();
    for comp in name.split('/') {
        let found = fs::read_dir(&cur).ok().and_then(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned())
            .find(|n| n.eq_ignore_ascii_case(comp)));
        cur.push(found.as_deref().unwrap_or(comp));
    }
    cur
}

pub struct Run { pub out: String, pub exit: Exit, pub dir: PathBuf, pub rescans: usize, pub restored: usize }

/// Edit `file` with the keys on a 100x30 screen in a fresh fixture directory. `out` holds the dumps and the message.
pub fn edit(keys: &str, style: Style, file: &str) -> Run { edit_on(keys, style, file, (1200, 540), 2, true) }

pub fn edit_on(keys: &str, style: Style, file: &str, px: (u32, u32), scale: u32, with_fixtures: bool) -> Run {
    let dir = temp_dir();
    if with_fixtures { fixtures(&dir); }
    let mut con = Console::with_scale(MemPlatform::new(px.0, px.1).with_script(keys), scale);
    let mut vfs = StdFs::new(&dir, "/");
    let name = if style == Style::Nano { "nano" } else { "edit" };
    let exit = edit_core::run(&mut con, &mut vfs, &[name.to_string(), file.to_string()], style);
    con.close();
    let restored = con.platform().restored;
    let mut out = con.platform().out.clone();
    if !exit.message.is_empty() { out.push_str(&exit.message); out.push('\n'); }
    Run { out, exit, dir, rescans: vfs.rescans, restored }
}

/// The report of host_edit.c for one file: size and content, only the ends of long files.
pub fn show(root: &Path, name: &str) -> String {
    let p = real(root, name);
    let Ok(md) = fs::metadata(&p) else { return format!("--- {} not present ---\n", name) };
    if !md.is_file() { return format!("--- {} is not a regular file ---\n", name); }
    let mut data = fs::read(&p).unwrap();
    data.truncate(300 * 1024 - 1);                                  // the C harness reads into a buffer of that size
    let n = data.len();
    let lines = data.iter().filter(|&&c| c == b'\n').count();
    let mut s = String::new();
    if n > 400 {
        s += &format!("--- {} ({} bytes, {} lines) ---\n", name, n, lines);
        for (l, line) in data.split_inclusive(|&c| c == b'\n').take(lines).enumerate() {
            if l < 2 || l >= lines - 2 { s += &String::from_utf8_lossy(line); } else if l == 2 { s += "[...]\n"; }
        }
        return s;
    }
    s += &format!("--- {} ({} bytes) ---\n{}", name, n, String::from_utf8_lossy(&data));
    if n > 0 && data[n - 1] != b'\n' { s.push('\n'); }
    s
}

/// One session in the golden-file format: title, screen dumps and messages, then the files named after the style.
pub fn session(title: &str, keys: &str, style: Style, files: &[&str]) -> String {
    let r = edit(keys, style, files[0]);
    let mut o = format!("== {}\n{}", title, r.out);
    for f in files { o += &show(&r.dir, f); }
    fs::remove_dir_all(&r.dir).ok();
    o
}

pub fn golden(name: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/cases").join(name);
    fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {}", p.display(), e))
}

pub fn compare(actual: &str, expected: &str) {
    if actual == expected { return; }
    let (a, e): (Vec<&str>, Vec<&str>) = (actual.lines().collect(), expected.lines().collect());
    for i in 0..a.len().max(e.len()) {
        if a.get(i) != e.get(i) { panic!("first difference at line {}:\n  actual:   {:?}\n  expected: {:?}", i + 1, a.get(i), e.get(i)); }
    }
    panic!("outputs differ only in trailing whitespace");
}

pub fn bs(n: usize) -> String { "<bs>".repeat(n) }
