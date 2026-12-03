use super::*;
use nova_fs::std_fs::StdFs;
use std::path::PathBuf;

struct Dir(PathBuf);
impl Drop for Dir { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
fn dir(tag: &str) -> Dir {
    let d = std::env::temp_dir().join(format!("coreutils-{}-{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    Dir(d)
}

fn go(d: &Dir, line: &str, stdin: Option<&str>) -> (i32, String) {
    let mut fs = StdFs::new(&d.0, "/");
    let words: Vec<String> = nova_fs::args::parse_args(line);
    let mut env = Env { fs: &mut fs, stdin: stdin.map(str::as_bytes), out: Vec::new(), piped_out: true };
    let st = run(&words[0], &words[1..], &mut env);
    (st, String::from_utf8(env.out).unwrap())
}
fn out(d: &Dir, line: &str, stdin: &str) -> String { go(d, line, Some(stdin)).1 }

#[test]
fn filters() {
    let d = dir("filters");
    let text = "pear\napple\napple\nFig 10\n";
    assert_eq!(out(&d, "head -2", text), "pear\napple\n");
    assert_eq!(out(&d, "tail -n 1", text), "Fig 10\n");
    assert_eq!(out(&d, "grep -n ^a.*e$", text), "2:apple\n3:apple\n");
    assert_eq!(out(&d, "grep -ic fig", text), "1\n");
    assert_eq!(out(&d, "grep -v [ae]", text), "Fig 10\n");
    assert_eq!(go(&d, "grep zzz", Some(text)).0, 1);
    assert_eq!(out(&d, "wc -l", text), "4\n");
    assert_eq!(out(&d, "sort -u", text), "Fig 10\napple\npear\n");
    assert_eq!(out(&d, "sort -n", "10\n9\n-1\n"), "-1\n9\n10\n");
    assert_eq!(out(&d, "uniq -c", "a\na\nb\n"), "      2 a\n      1 b\n");
    assert_eq!(out(&d, "cut -d : -f 1,3-", "a:b:c:d\nplain\n"), "a:c:d\nplain\n");
    assert_eq!(out(&d, "cut -c2-3", "abcd\n"), "bc\n");
    assert_eq!(out(&d, "tr a-z A-Z", "ab-1\n"), "AB-1\n");
    assert_eq!(out(&d, "tr -d \\n", "a\nb\n"), "ab");
    assert_eq!(out(&d, "rev", "abc\n"), "cba\n");
    assert_eq!(out(&d, "seq 3 -1 1", ""), "3\n2\n1\n");
    assert_eq!(go(&d, "head", None).0, 2);
    assert_eq!(go(&d, "head -x", Some("")).0, 2);
}

#[test]
fn files() {
    let d = dir("files");
    std::fs::create_dir(d.0.join("src")).unwrap();
    std::fs::write(d.0.join("src/a.txt"), "hello\n").unwrap();
    std::fs::write(d.0.join("src/b.rs"), "fn main() {}\n").unwrap();
    assert_eq!(out(&d, "ls src", ""), "a.txt\nb.rs\n");
    assert_eq!(out(&d, "ls src/*.rs", ""), "src/b.rs\n");
    assert_eq!(go(&d, "cp src copy", None).0, 1);                       // a directory needs -r
    assert_eq!(go(&d, "cp -r src copy", None), (0, String::new()));
    assert_eq!(go(&d, "cp -r src src/inner", None).0, 1);
    assert_eq!(go(&d, "mv copy/a.txt copy/c.txt", None), (0, String::new()));
    assert_eq!(out(&d, "find copy -type f", ""), "copy/b.rs\ncopy/c.txt\n");
    assert_eq!(out(&d, "find . -name *.txt", ""), "./copy/c.txt\n./src/a.txt\n");
    assert_eq!(out(&d, "grep -r hello src", ""), "src/a.txt:hello\n");
    assert_eq!(out(&d, "du -s src", ""), "1\tsrc\n");
    assert_eq!(go(&d, "rm copy", None).0, 1);
    assert_eq!(go(&d, "rm -r /", None).0, 1);
    assert_eq!(go(&d, "rm -rf copy nothing", None), (0, String::new()));
    assert!(!d.0.join("copy").exists());
    go(&d, "touch new", None);
    assert!(d.0.join("new").exists());
    assert_eq!(out(&d, "tee t.txt", "x\n"), "x\n");
    assert_eq!(std::fs::read_to_string(d.0.join("t.txt")).unwrap(), "x\n");
    assert_eq!(out(&d, "basename /a/b.rs .rs", ""), "b\n");
    assert_eq!(out(&d, "dirname /a/b.rs", ""), "/a\n");
}

#[test]
fn cat_mkdir_cmp_xxd() {
    let d = dir("more");
    assert_eq!(go(&d, "mkdir -p a/b", None), (0, String::new()));
    assert_eq!(go(&d, "mkdir a", None).0, 1);
    std::fs::write(d.0.join("a/x"), "one\ntwo\n").unwrap();
    std::fs::write(d.0.join("a/y"), "one\ntwX\n").unwrap();
    assert_eq!(out(&d, "cat -n a/x -", "z\n"), "     1\tone\n     2\ttwo\n     3\tz\n");
    assert_eq!(go(&d, "cmp a/x a/x", None), (0, String::new()));
    assert_eq!(go(&d, "cmp a/x a/y", None), (1, "a/x a/y differ: byte 7, line 2\n".into()));
    assert_eq!(out(&d, "xxd", "AB"), "00000000: 4142                                     AB\n");
    assert_eq!(go(&d, "rmdir a", None).0, 1);
    assert_eq!(go(&d, "rmdir a/b", None), (0, String::new()));
}

#[test]
fn every_name_is_known() {
    let d = dir("names");
    for n in NAMES { assert!(!go(&d, n, Some("")).1.contains("unknown utility"), "{}", n); }
}

#[test]
fn wildcards() {
    assert!(wild("*.rs", "Main.RS") && wild("a?c*", "abcdef") && wild("*", "") && !wild("*.rs", "a.rsx") && !wild("a?", "a"));
}
