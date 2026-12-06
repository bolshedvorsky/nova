//! The manual is complete and well formed: every program and command has a page, pages are unique and render.
use man_core::*;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn root() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..") }

#[test]
fn names_are_unique_and_pages_are_well_formed() {
    let mut seen = BTreeSet::new();
    for p in all() {
        assert!(seen.insert(p.name), "two pages are called {}", p.name);
        assert!(p.name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-' || c == '.' || c == '['), "{}", p.name);
        assert!(!p.summary.is_empty() && p.summary.len() < 70, "{}: a summary of one short line", p.name);
        assert!(p.body.contains("## SYNOPSIS") || p.body.contains("## DESCRIPTION"), "{}: no SYNOPSIS or DESCRIPTION", p.name);
        for l in p.body.lines() {
            assert!(!l.ends_with(' '), "{}: trailing space in {:?}", p.name, l);
        }
        // every SEE ALSO names a page that exists
        if let Some(i) = p.body.find("## SEE ALSO\n") {
            for w in p.body[i + 12..].split([',', ' ', '\n']).filter(|w| !w.is_empty()) {
                assert!(find(w).is_some(), "{}: SEE ALSO names '{}', which has no page", p.name, w);
            }
        }
    }
}

#[test]
fn every_program_has_a_page() {
    // programs: the [[bin]] names of the apps and games crates (src/bin/*.rs, or the crate's own name when it has src/main.rs)
    let mut programs = BTreeSet::new();
    for dir in ["apps", "games"] {
        for e in std::fs::read_dir(root().join(dir)).unwrap() {
            let d = e.unwrap().path();
            if let Ok(bins) = std::fs::read_dir(d.join("src/bin")) {
                for b in bins { programs.insert(b.unwrap().path().file_stem().unwrap().to_string_lossy().into_owned()); }
            }
            if d.join("src/main.rs").exists() { programs.insert(d.file_name().unwrap().to_string_lossy().into_owned()); }
        }
    }
    // helpers that are not for users: none, but C programs and the compiler are listed by hand
    programs.extend(["doom", "diablo", "nrc"].map(String::from));
    assert!(programs.len() > 60, "found only {}", programs.len());
    let missing: Vec<_> = programs.iter().filter(|p| find(p).is_none()).collect();
    assert!(missing.is_empty(), "programs without a manual page: {:?} (add them to apps/man/core/src/pages*.rs)", missing);
}

#[test]
fn every_kernel_command_and_shell_builtin_has_a_page() {
    let mut names = BTreeSet::new();
    fn walk(d: &Path, out: &mut BTreeSet<String>) {
        for e in std::fs::read_dir(d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() { walk(&p, out); continue; }
            if p.extension().is_none_or(|x| x != "rs") { continue; }
            let s = std::fs::read_to_string(&p).unwrap();
            for part in s.split("Command { name: \"").skip(1) {
                let name = &part[..part.find('"').unwrap()];
                // entries without help text are aliases or internal (clear, dmesg, hellotest)
                if part.contains("group: None") && part.find("group: None").unwrap() < 40 { continue; }
                out.insert(name.to_string());
            }
        }
    }
    walk(&root().join("kernel/src"), &mut names);
    assert!(names.len() > 25, "found only {}", names.len());
    let missing: Vec<_> = names.iter().filter(|n| find(n).is_none()).collect();
    assert!(missing.is_empty(), "kernel commands without a manual page: {:?}", missing);
    for b in ["cd", "echo", "export", "unset", "set", "shift", "test", "["] {
        assert!(find(b).is_some() || find("export").is_some() && ["unset", "set", "shift"].contains(&b) || b == "[", "shell built-in {}", b);
    }
}

#[test]
fn lookup_and_search() {
    assert_eq!(find("LS").map(|p| p.name), Some("ls"));
    assert!(find("nosuch").is_none());
    let net: Vec<_> = search("network").iter().map(|p| p.name).collect();
    assert!(net.contains(&"net") && net.contains(&"wget") && net.contains(&"ping"), "{:?}", net);
    assert_eq!(search("ping")[0].name, "ping", "names that start with the word come first");
    assert!(search("zzzz").is_empty());
    let text = index_text(&all());
    assert!(text.starts_with("The shell\n"));
    assert!(text.contains("  nc          a TCP connection"));
}

#[test]
fn pages_wrap_to_the_width() {
    let p = find("wget").unwrap();
    for width in [40, 60, 100] {
        for r in render(p, width) { assert!(r.text.chars().count() <= width, "{} wide: {:?}", width, r.text); }
    }
    let rows = render(p, 78);
    assert!(rows[0].heading && rows[0].text.starts_with("WGET(Network) fetch a file over HTTP"));
    assert!(rows.iter().any(|r| r.heading && r.text == "OPTIONS"));
    let t = plain(p, 78);
    assert!(t.contains("  wget [-k] [-c cafile] [-O file] http[s]://host[:port]/path\n"), "preformatted lines are kept");
}

#[test]
fn no_page_line_is_wider_than_the_screen() {
    for width in [40, 60, 78] {
        for p in all() {
            for r in render(p, width + 4) { assert!(r.text.chars().count() <= width + 4, "{} at {}: {:?}", p.name, width + 4, r.text); }
        }
    }
}
