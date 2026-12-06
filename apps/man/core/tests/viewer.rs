//! The viewer on a fake 100x30 screen with scripted keys.
use man_core::{find, viewer};
use nova_tui::testing::MemPlatform;
use nova_tui::Console;
use std::cell::RefCell;
use std::rc::Rc;

/// The screens `<dump>` captured, as rows of text.
fn session(keys: &str, first: Option<&str>) -> Vec<Vec<String>> { session_on(keys, first, 960) }

fn session_on(keys: &str, first: Option<&str>, height: u32) -> Vec<Vec<String>> {
    let sink = Rc::new(RefCell::new(String::new()));
    let mut p = MemPlatform::new(1600, height).with_script(keys);
    p.sink = Some(sink.clone());
    p.poll_fallback = true;
    let mut con = Console::with_scale(p, 2);
    let status = viewer::run(&mut con, first.and_then(find), &mut || {});
    assert_eq!(status, 0);
    let out = sink.borrow().clone();
    let (mut all, mut cur) = (Vec::new(), Vec::new());
    for l in out.lines() {
        if l == "-----" { all.push(std::mem::take(&mut cur)); }
        else if l.len() >= 3 && l[..2].trim().parse::<usize>().is_ok() && l.as_bytes()[2] == b' ' { cur.push(l[3..].trim_end().to_string()); }
    }
    all
}

#[test]
fn the_index_lists_every_group_and_opens_a_page() {
    let s = session("<dump><down><down><enter><dump>q<dump>q", None);
    let index = &s[0];
    assert_eq!(index.len(), 30);
    assert!(index[0].starts_with(" Nova manual   ") && index[0].contains("commands and programs"));
    assert_eq!(index[1], " The shell");
    assert!(index[2].starts_with("   cd          change the current directory"), "{:?}", index[2]);
    assert!(index[29].starts_with(" Enter open"));
    let page = &s[1];                                                 // two Downs and Enter: the third page of the shell group
    assert!(page[0].starts_with(" man export   line 1-"), "{:?}", page[0]);
    assert!(page[1].starts_with("EXPORT(The shell) variables and arguments"), "{:?}", page[1]);
    assert!(page.iter().any(|l| l == "SYNOPSIS"));
    assert_eq!(s[2][0].split_whitespace().take(2).collect::<Vec<_>>(), ["Nova", "manual"], "q returns to the index");
}

#[test]
fn a_page_can_be_opened_at_once_scrolled_and_searched() {
    // 1600x320 at scale 2: 100x10 cells, eight rows of page; wget is 22 rows long
    let s = session_on("<dump><pgdn><dump>/redirections<enter><dump>q<dump>q", Some("wget"), 320);
    assert!(s[0][0].starts_with(" man wget   line 1-8 of 22"), "{:?}", s[0][0]);
    assert_eq!(s[0][1], "WGET(Network) fetch a file over HTTP or HTTPS");
    assert!(s[1][0].starts_with(" man wget   line 8-15 of 22"), "PgDn scrolls a page less one row: {:?}", s[1][0]);
    assert!(s[2].iter().any(|l| l.contains("redirections")), "the hit is on screen");
    assert!(s[3][0].starts_with(" Nova manual"), "q goes back to the index");
}

#[test]
fn searching_the_index_filters_it_and_esc_shows_everything_again() {
    let s = session("/network<enter><dump><esc><dump>q", None);
    assert!(s[0][0].contains("matches for \"network\""), "{:?}", s[0][0]);
    assert!(s[0].iter().any(|l| l.starts_with("   wget")) && s[0].iter().any(|l| l.starts_with("   nc ")));
    assert!(!s[0].iter().any(|l| l.starts_with("   cat ")), "only the matches");
    assert!(s[1][0].contains("commands and programs"));
}

#[test]
fn a_tiny_screen_is_refused() {
    let p = MemPlatform::new(8 * 30, 16 * 5).with_script("q");
    let mut con = Console::with_scale(p, 1);
    assert_eq!(viewer::run(&mut con, None, &mut || {}), 1);
}
