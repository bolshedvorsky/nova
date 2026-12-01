//! Scripted sessions of the code editor: a fake screen, a temp directory and a canned compiler.
use code_core::{error_line, exe_name, Runner};
use nova_fs::std_fs::StdFs;
use nova_tui::testing::MemPlatform;
use nova_tui::Console;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// Records every command; `nrc` answers with `nrc_reply`, anything else (the program) with `run_reply`.
struct Fake { cmds: Vec<String>, nrc_reply: (i32, String), run_reply: (i32, String) }

impl Runner for Fake {
    fn exec(&mut self, line: &str) -> (i32, Vec<u8>) {
        self.cmds.push(line.to_string());
        let r = if line.starts_with("nrc ") { &self.nrc_reply } else { &self.run_reply };
        (r.0, r.1.clone().into_bytes())
    }
}

fn fake() -> Fake { Fake { cmds: Vec::new(), nrc_reply: (0, String::new()), run_reply: (0, "hello from the program\n".into()) } }

struct Run { out: String, dir: PathBuf, cmds: Vec<String> }

fn session(file: &str, text: Option<&str>, keys: &str, mut f: Fake) -> Run {
    let dir = std::env::temp_dir().join(format!("code-test-{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::SeqCst)));
    fs::create_dir_all(&dir).unwrap();
    if let Some(t) = text { fs::write(dir.join(file), t).unwrap(); }
    let mut con = Console::with_scale(MemPlatform::new(1200, 540).with_script(keys), 2);
    let mut vfs = StdFs::new(&dir, "/");
    let args: Vec<String> = if file.is_empty() { vec!["code".into()] } else { vec!["code".into(), file.into()] };
    let exit = code_core::run(&mut con, &mut vfs, &mut f, &args);
    con.close();
    let _ = exit;
    Run { out: con.platform().out.clone(), dir, cmds: f.cmds }
}

fn read(r: &Run, name: &str) -> String { fs::read_to_string(r.dir.join(name)).unwrap_or_default() }

#[test]
fn names_and_error_lines() {
    assert_eq!(exe_name("/demo/hello.rs"), "/demo/hello.efi");
    assert_eq!(exe_name("PRIMES.RS"), "PRIMES.efi");
    assert_eq!(exe_name("notes"), "notes.efi");
    assert_eq!(error_line("nrc: error (line 12, /demo/hello.rs): expected ';'", "/demo/hello.rs", 20), Some(12));
    assert_eq!(error_line("nrc: error (line 3, other.rs): x", "hello.rs", 9), None);
    assert_eq!(error_line("nrc: error: no efi_main", "hello.rs", 9), None);
    assert_eq!(error_line("nrc: error (line 442): wrong number", "hello.rs", 9), None);
    assert_eq!(error_line("nrc: error (line 4): x", "hello.rs", 9), Some(4));
}

#[test]
fn f5_saves_builds_and_runs() {
    let r = session("a.rs", Some("fn main() -> i32 { 0 }\n"), "x<f5><dump><f10>n", fake());
    assert_eq!(r.cmds, vec!["nrc a.rs -o a.efi".to_string(), "a.efi".to_string()]);
    assert!(read(&r, "a.rs").starts_with("xfn main"), "the edit was saved before the build");
    assert!(r.out.contains("RUN a.efi"), "{}", r.out);
    assert!(r.out.contains("hello from the program"), "{}", r.out);
    assert!(r.out.contains("[exit status 0]"), "{}", r.out);
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn build_error_jumps_to_the_line_and_stops() {
    let mut f = fake();
    f.nrc_reply = (1, "nrc: error (line 3, a.rs): expected ';'\n".into());
    let r = session("a.rs", Some("l1\nl2\nl3\nl4\n"), "<f5><dump>X<f10>n", f);
    assert_eq!(r.cmds, vec!["nrc a.rs -o a.efi".to_string()], "no run after a failed build");
    assert!(r.out.contains("BUILD FAILED"), "{}", r.out);
    assert!(r.out.contains("Ln 3, Col 1"), "{}", r.out);
    assert!(r.out.contains("expected ';'"), "{}", r.out);
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn f6_builds_without_running() {
    let r = session("b.rs", Some("fn main() {}\n"), "<f6><dump><f10>", fake());
    assert_eq!(r.cmds, vec!["nrc b.rs -o b.efi".to_string()]);
    assert!(r.out.contains("BUILD OK"), "{}", r.out);
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn untitled_buffer_asks_for_a_name_on_run() {
    let r = session("", None, "fn main(){}<f5>t.rs<enter><f10>", fake());
    assert_eq!(r.cmds, vec!["nrc t.rs -o t.efi".to_string(), "t.efi".to_string()]);
    assert!(read(&r, "t.rs").starts_with("fn main(){}#![no_main]"), "untitled starts from the template");
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn auto_indent_and_brace_handling() {
    let r = session("c.rs", None, "fn main() {<enter>let x = 1;<enter>}<^s><f10>", fake());
    assert_eq!(read(&r, "c.rs"), "fn main() {\n    let x = 1;\n}");
    let r2 = session("d.rs", None, "fn f() {}<left><enter>x<^s><f10>", fake());
    assert_eq!(read(&r2, "d.rs"), "fn f() {\n    x\n}");
    fs::remove_dir_all(&r.dir).ok();
    fs::remove_dir_all(&r2.dir).ok();
}

#[test]
fn line_commands_and_tab() {
    let r = session("e.rs", Some("a\nb\n"), "<tab>x<home><^t><^d><down><^k><^u><^u><^s><f10>", fake());
    // "    xa", commented at the indent, duplicated; the line below is cut and pasted twice
    assert_eq!(read(&r, "e.rs"), "    // xa\n    // xa\nb\nb\n");
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn quit_asks_when_modified() {
    let r = session("f.rs", Some("q\n"), "z<f10>n", fake());
    assert_eq!(read(&r, "f.rs"), "q\n");
    let r2 = session("f.rs", Some("q\n"), "z<f10>y", fake());
    assert_eq!(read(&r2, "f.rs"), "zq\n");
    fs::remove_dir_all(&r.dir).ok();
    fs::remove_dir_all(&r2.dir).ok();
}

#[test]
fn a_directory_is_refused() {
    let dir = std::env::temp_dir().join(format!("code-test-dir-{}", std::process::id()));
    fs::create_dir_all(dir.join("sub")).unwrap();
    let mut con = Console::with_scale(MemPlatform::new(1200, 540).with_script(""), 2);
    let mut vfs = StdFs::new(&dir, "/");
    let e = code_core::run(&mut con, &mut vfs, &mut fake(), &["code".to_string(), "sub".to_string()]);
    assert_eq!((e.status, e.message.as_str()), (1, "that is a directory"));
    fs::remove_dir_all(&dir).ok();
}
