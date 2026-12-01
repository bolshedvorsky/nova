//! The C file manager's scripted sessions (tests/run_nc_tests.sh), replayed on the Rust port with the same keys, the same
//! 100x30 screen and compared with the same golden files (tests/cases/nc.expected and nc_case.expected), byte for byte.
mod common;
use common::*;

fn golden(name: &str) -> String {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/cases").join(name);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {}", p.display(), e))
}

#[derive(Clone, Copy)]
enum Show { Tree, Log, None }

/// One session in the format of run_nc_tests.sh: title, screen dumps and program output, a blank line, then the result.
fn run(title: &str, nodir: bool, keys: &str, show: Show, start: Option<&str>) -> String {
    let s = session(keys, Options { no_dir_rename: nodir, start: start.map(String::from), ..Default::default() });
    let mut o = format!("== {}\n{}\n", title, s.out);
    match show {
        Show::Tree => o.push_str(&tree(&s.root)),
        Show::Log => if s.log.is_empty() { o.push_str("(nothing started)\n") } else { for l in &s.log { o.push_str(l); o.push('\n'); } },
        Show::None => {}
    }
    std::fs::remove_dir_all(&s.base).ok();
    o
}

fn compare(actual: &str, expected: &str) {
    if actual == expected { return; }
    let (a, e): (Vec<&str>, Vec<&str>) = (actual.lines().collect(), expected.lines().collect());
    for i in 0..a.len().max(e.len()) {
        if a.get(i) != e.get(i) { panic!("first difference at line {}:\n  actual:   {:?}\n  expected: {:?}", i + 1, a.get(i), e.get(i)); }
    }
    panic!("outputs differ only in trailing whitespace");
}

#[test]
fn main_sessions_match_the_c_golden_file() {
    let mv = format!("{}<enter><tab>{}<f5><enter><f7>tmp<enter><home>{}<f6>{}tmp<enter><dump>", dn(2), dn(4), dn(2), bs_300());
    let mut out = String::new();
    out += &run("panels: sorted case-insensitively, <DIR> and sizes", false, "<dump>", Show::None, None);
    out += &run("preview panel (large file, then text file) and help", false, &format!("{}p<dump><down><dump><down><dump>h<dump><esc><f10>", dn(6)), Show::None, None);
    out += &run("copy a file into the other panel, make a directory, move a directory tree (rename)", false, &mv, Show::Tree, None);
    out += &run("move a directory tree when the volume cannot rename directories (copy + delete)", true, &mv, Show::Tree, None);
    out += &run("a directory is never copied into itself", false, &format!("{}<enter><tab>{}<f5><enter><dump>", dn(2), dn(2)), Show::Tree, None);
    out += &run("an existing destination is never overwritten", false, &format!("{}<enter><tab>{}<f5><enter><dump>", dn(2), dn(8)), Show::Tree, None);
    out += &run("copy a whole tree to a typed path, delete it (non-empty refused, then emptied from inside)", false,
        &format!("{}<f5>{}copy2<enter><home><down><f8>y<dump><enter><down><enter><down><f8>y<bs><f8>y<dump>", dn(2), bs_300()), Show::Tree, None);
    out += &run("delete a file and an empty directory", false, &format!("{}<f8>y<home><down><f8>y<dump>", dn(4)), Show::Tree, None);
    out += &run("make a directory that exists", false, "<f7>src<enter><dump>", Show::Tree, None);
    out += &run("new file: created empty, then the editor is started", false, "<f2>fresh.txt<enter><dump>", Show::Log, None);
    out += &run("edit (F4) starts the editor program", false, &format!("{}<f4>", dn(8)), Show::Log, None);
    out += &run("a large file is neither viewed nor edited", false, &format!("{}<f4><dump><f3><dump>", dn(6)), Show::None, None);
    out += &run("run a .c file (F9) and a native program (Enter)", false, &format!("{}<f9><enter>{}<enter><enter>", dn(5), dn(5)), Show::Log, None);
    out += &run("view a long file (PgDn, End)", false, &format!("{}<f3><pgdn><dump><end><dump><esc>", dn(7)), Show::None, None);
    out += &run("start directory argument, going up with Backspace", false, "<dump><bs><dump>", Show::None, Some("src"));
    compare(&out, &golden("nc.expected"));
}

#[test]
fn case_sessions_match_the_c_golden_file() {
    let mut out = String::new();
    out += &run("case-insensitive: rename to another letter case; copying onto the same name changes nothing", false,
        &format!("{}<f6>{}report.txt<enter><dump><home>{}<f5>{}FIB.C<enter><dump>", dn(9), bs_300(), dn(4), bs_300()), Show::Tree, None);
    out += &run("case-insensitive: a destination that differs only in case already exists", false,
        &format!("{}<f5>{}NOTES.TXT<enter><dump>", dn(5), bs_300()), Show::Tree, None);
    compare(&out, &golden("nc_case.expected"));
}
