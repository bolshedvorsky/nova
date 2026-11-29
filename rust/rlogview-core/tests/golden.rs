//! The C log viewer's scripted sessions (tests/run_logview_tests.sh) replayed on the Rust port: same fake kernel log,
//! same keys, same 100x30 screen, compared with tests/cases/logview.expected.
//!
//! One deliberate difference: the C program left the last screen column free (writing it would scroll the firmware
//! console), the Rust console has no such limit and uses the full width. The only visible effect in the golden file is the
//! header of the "not found" session, one character longer. Both sides are therefore cut at 99 columns before comparing.
mod common;
use common::*;

fn run(title: &str, keys: &str) -> String {
    let s = session(keys);
    format!("== {}\n{}[exit {}]\n", title, s.out, s.exit.status)
}

/// Dump rows ("%2d text" or "%2d [%02X] text") cut to the 99 text columns the C program used.
fn cut_to_c_width(s: &str) -> String {
    s.lines().map(|l| {
        let b = l.as_bytes();
        let dump_row = b.len() >= 3 && b[0..2].iter().all(|c| c.is_ascii_digit() || *c == b' ') && b[2] == b' ' && b[1].is_ascii_digit();
        if !dump_row { return l.to_string(); }
        let prefix = if b.len() >= 7 && b[3] == b'[' && b[6] == b']' { 7 } else { 3 };
        let text: String = l.chars().take(prefix + 99).collect();
        text.trim_end().to_string()
    }).collect::<Vec<_>>().join("\n") + "\n"
}

fn compare(actual: &str, expected: &str) {
    let (a, e) = (cut_to_c_width(actual), cut_to_c_width(expected));
    if a == e { return; }
    let (al, el): (Vec<&str>, Vec<&str>) = (a.lines().collect(), e.lines().collect());
    for i in 0..al.len().max(el.len()) {
        if al.get(i) != el.get(i) { panic!("first difference at line {}:\n  actual:   {:?}\n  expected: {:?}", i + 1, al.get(i), el.get(i)); }
    }
    panic!("outputs differ only in trailing whitespace");
}

#[test]
fn sessions_match_logview_expected() {
    let mut o = String::new();
    o += &run("start: follows the end of the log", "<dumpc>q");
    o += &run("scroll: Home, PgDn, Up pause following", "<home><dump><pgdn><dump><up><dump>q");
    o += &run("level filter: 3 = warning and worse, 6 = everything", "3<dump>6<dump>q");
    o += &run("facility filter: f f, then F back, F again", "ff<dump>F<dump>FF<dump>q");
    o += &run("search: / text, n, N, not found", "/tablet<enter><dumpc>n<dump>N<dump>/nosuchthing<enter><dump>q");
    o += &run("live entries arrive while following", "<idle><idle><dump>q");
    o += &run("paused: new entries do not move the view", "<up><idle><idle><dump><end><dump>q");
    o += &run("clear the kernel log", "c<dump><idle><dump>q");
    o += &run("sideways scrolling", "<right><right><dump><left><left><left><dump>q");
    o += &run("Esc quits", "<esc>");
    compare(&o, &golden("logview.expected"));
}
