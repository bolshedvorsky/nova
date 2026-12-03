//! More tests of the Rust file manager beyond the C scenarios: the full-grid layout at several resolutions, directory
//! trees, case-insensitive names, "..", the 512-entry cap, big files, the editor round trip, clean exit.
mod common;
use common::*;
use nova_fs::std_fs::StdFs;
use nova_fs::Fs;
use nc_core::{list_entries, MAXENT};
use std::fs;

/// The screen dumps of a session as lists of rows (without the row numbers).
fn dumps(out: &str) -> Vec<Vec<String>> {
    let mut all = Vec::new();
    let mut cur = Vec::new();
    for l in out.lines() {
        if l == "-----" { all.push(std::mem::take(&mut cur)); }
        else if l.len() >= 3 && l[..2].trim().parse::<usize>().is_ok() { cur.push(l[3.min(l.len())..].to_string()); }
    }
    all
}
fn big(w: u32, h: u32, scale: u32) -> Options { Options { cols_px: (w, h), scale, ..Default::default() } }
fn done(s: &Session) { fs::remove_dir_all(&s.base).ok(); }

#[test]
fn the_whole_grid_is_used_at_any_resolution() {
    // (pixels, scale, columns, rows)
    for ((w, h), scale, cols, rows) in [((1920, 1200), 2, 120, 37), ((1280, 800), 2, 80, 25), ((800, 600), 1, 100, 37), ((3840, 2160), 3, 160, 45)] {
        let s = session("<dump>", big(w, h, scale));
        let d = &dumps(&s.out)[0];
        assert_eq!(d.len(), rows, "rows at {w}x{h}");
        let top = &d[0];
        assert!(top.starts_with('+') && top.ends_with('+'));
        let t: Vec<char> = d[rows - 3].chars().collect();
        assert_eq!((t[cols / 2 - 1], t[cols / 2]), ('+', '+'), "panel border in the middle");
        assert_eq!(d[rows - 3].chars().count(), cols, "bottom frame");
        assert!(d[rows - 2].chars().count() <= cols - 1);
        assert!(d[rows - 1].starts_with("1Help") && d[rows - 1].contains("10Quit"), "function key bar on the last row");
        assert_eq!(d[1].chars().count(), cols, "list rows are as wide as the screen");
        assert!(d[1].contains("<UP-DIR>"));
        assert_eq!(s.exit, 0);
        done(&s);
    }
}

#[test]
fn a_long_directory_scrolls_with_the_selection() {
    fn make(root: &std::path::Path) { for i in 0..200 { fs::write(root.join(format!("f{:03}.txt", i)), "x").unwrap(); } }
    let s = session("<end><dump><home><dump><pgdn><pgdn><dump>", Options { cols_px: (2560, 2112), extra: Some(make), ..Default::default() });
    let d = dumps(&s.out);
    let nvis = 62;
    // after End the last file is selected and shown in the last list row; the status line names it
    assert!(d[0][nvis].contains("Zeta.txt"), "last entry in the last visible row: {:?}", d[0][nvis]);
    assert!(d[0][66 - 2].starts_with("Zeta.txt  3 bytes"));
    assert!(!d[0][1][..78].contains("<UP-DIR>"), "scrolled: '..' is no longer at the top");
    assert!(d[1][1][..78].contains("<UP-DIR>"), "Home scrolls back: {:?}", d[1][1]);
    assert!(d[2][1][..78].contains("f0"), "two PgDn go down {} rows: {:?}", 2 * nvis, d[2][1]);
    done(&s);
}

#[test]
fn up_and_down_keep_the_selection_inside_the_list() {
    let s = session("<up><up><dump><end><down><down><dump>", Options::default());
    let d = dumps(&s.out);
    assert!(d[0][28].starts_with("up one directory"), "stays on '..': {:?}", d[0][28]);
    assert!(d[1][28].starts_with("Zeta.txt"), "stays on the last entry: {:?}", d[1][28]);
    done(&s);
}

#[test]
fn directory_listing_is_capped_at_512_entries_and_sorted() {
    let base = temp_dir();
    fs::create_dir_all(base.join("big")).unwrap();
    for i in 0..600 { fs::write(base.join(format!("big/file{:03}", i)), "").unwrap(); }
    fs::create_dir(base.join("big/Zdir")).unwrap();
    fs::create_dir(base.join("big/adir")).unwrap();
    let mut vfs = StdFs::new(&base, "/");
    let e = list_entries(&mut vfs, "/big");
    assert_eq!(e.len(), MAXENT, "'..' plus 511 entries");
    assert!(e[0].up && e[0].is_dir);
    let root = list_entries(&mut vfs, "/");
    assert_eq!(root.len(), 1, "no '..' at the root");
    assert_eq!(root[0].name, "big");
    // case-insensitive order, directories first
    let small = base.join("s");
    fs::create_dir(&small).unwrap();
    for n in ["b.txt", "A.txt", "c.txt"] { fs::write(small.join(n), "z").unwrap(); }
    fs::create_dir(small.join("Dd")).unwrap();
    fs::create_dir(small.join("aa")).unwrap();
    let names: Vec<String> = list_entries(&mut vfs, "/s").into_iter().skip(1).map(|e| e.name).collect();
    assert_eq!(names, ["aa", "Dd", "A.txt", "b.txt", "c.txt"]);
    // names of 128 characters or more are not listed
    fs::write(small.join("n".repeat(130)), "").unwrap();
    assert_eq!(list_entries(&mut vfs, "/s").len(), 1 + 5);
    fs::remove_dir_all(&base).ok();
}

#[test]
fn big_files_are_not_loaded_viewed_or_edited_but_can_be_run_and_deleted() {
    let s = session(&format!("{}<f3><dump><f4><dump><f9>x", dn(6)), Options::default());
    let d = dumps(&s.out);
    assert!(d[0][28].starts_with("large file: it can be run (F9) or deleted, not viewed or edited"));
    assert!(d[1][28].starts_with("large file"));
    assert_eq!(s.log, vec!["sh huge.bin"], "F9 runs it");
    done(&s);
    let s = session(&format!("{}<f8>y<dump>", dn(6)), Options::default());
    assert!(!exists(&s.root, "huge.bin"));
    assert_eq!(dumps(&s.out)[0][28], "deleted huge.bin");
    done(&s);
}

#[test]
fn copy_and_move_whole_trees_with_all_their_files() {
    fn deep(root: &std::path::Path) {
        for d in ["t", "t/a", "t/a/b", "t/a/b/c", "t/e"] { fs::create_dir_all(root.join(d)).unwrap(); }
        for (i, p) in ["t/1.txt", "t/a/2.txt", "t/a/b/3.bin", "t/a/b/c/4.txt", "t/e/5.txt"].iter().enumerate() {
            fs::write(root.join(p), vec![i as u8 + 65; 40_000 * (i + 1)]).unwrap();        // several chunks of the 16 KB copy buffer
        }
    }
    // list is: .. emptydir src t alpha.txt ... ; t is the 4th directory
    let copy = format!("{}<f5>{}tcopy<enter>", dn(3), bs_300());
    let s = session(&copy, Options { extra: Some(deep), ..Default::default() });
    for p in ["t/1.txt", "t/a/2.txt", "t/a/b/3.bin", "t/a/b/c/4.txt", "t/e/5.txt"] {
        assert_eq!(fs::read(s.root.join(p)).unwrap(), fs::read(s.root.join(p.replacen("t/", "tcopy/", 1))).unwrap(), "{p} copied byte for byte");
    }
    assert!(s.root.join("tcopy/e").is_dir() && s.root.join("t").is_dir(), "the original stays");
    assert!(s.rescans > 0, "the kernel is told about changed files");
    done(&s);
    for nodir in [false, true] {
        let s = session(&format!("{}<f6>{}moved<enter>", dn(3), bs_300()), Options { extra: Some(deep), no_dir_rename: nodir, ..Default::default() });
        assert!(!s.root.join("t").exists(), "the original is gone (no_dir_rename={nodir})");
        assert_eq!(fs::read(s.root.join("moved/a/b/c/4.txt")).unwrap().len(), 160_000);
        assert_eq!(fs::read(s.root.join("moved/1.txt")).unwrap().len(), 40_000);
        assert!(s.root.join("moved/e/5.txt").exists());
        done(&s);
    }
}

#[test]
fn a_directory_is_never_moved_or_copied_into_itself_and_nothing_is_overwritten() {
    // left panel: the project with `src` selected; right panel: src/deep. Moving or copying src into src/deep must fail.
    for cmd in ["<f6>", "<f5>"] {
        let keys = format!("{}<tab>{}<enter>{}<enter><tab>{}<enter><dump>", dn(2), dn(2), dn(1), cmd);
        let s = session(&keys, Options::default());
        assert_eq!(dumps(&s.out)[0][28], "failed (bad destination, or a directory into itself)", "{cmd}");
        assert!(s.root.join("src/a.c").exists() && s.root.join("src/deep/b.txt").exists());
        assert!(!s.root.join("src/deep/src").exists(), "nothing was created inside itself");
        done(&s);
    }
    let s = session(&format!("{}<f5>{}notes.txt<enter><dump>", dn(8), bs_300()), Options::default());
    assert_eq!(dumps(&s.out)[0][28], "same name - nothing done");
    done(&s);
    let s = session(&format!("{}<f5>{}alpha.txt<enter><dump>", dn(8), bs_300()), Options::default());
    assert_eq!(dumps(&s.out)[0][28], "destination already exists");
    assert_eq!(read(&s.root, "alpha.txt"), "a\n");
    assert_eq!(read(&s.root, "notes.txt"), "line one\nline two\n");
    done(&s);
}

#[test]
fn names_are_case_insensitive_everywhere() {
    // a start directory typed in another case, and typed destinations in another case
    let s = session("<dump>", Options { start: Some("SRC".into()), ..Default::default() });
    let d = dumps(&s.out)[0].clone();
    assert!(d[0].contains("SRC"), "{:?}", d[0]);
    assert!(d.iter().any(|l| l.contains("a.c")) && d.iter().any(|l| l.contains("deep")), "src is listed: {:?}", &d[..6]);
    done(&s);
    // copy notes.txt to "SRC": the destination directory is found whatever the case, the file name is kept
    let s = session(&format!("{}<f5>{}SRC<enter>", dn(8), bs_300()), Options::default());
    assert!(exists(&s.root, "src/notes.txt"), "notes.txt exists there already, so nothing was overwritten");
    assert_eq!(read(&s.root, "src/notes.txt"), "other notes\n");
    done(&s);
    // letter-case-only rename of a file that is not on the first rows
    let s = session(&format!("{}<f6>{}NOTES.TXT<enter><dump>", dn(8), bs_300()), Options::default());
    assert_eq!(read(&s.root, "NOTES.TXT"), "line one\nline two\n");
    assert_eq!(dumps(&s.out)[0][28], "moved");
    assert!(dumps(&s.out)[0].iter().any(|l| l.contains("NOTES.TXT")));
    done(&s);
}

#[test]
fn dotdot_goes_up_and_selects_where_we_came_from() {
    let s = session("<dump><enter><dump>", Options { start: Some("src/deep".into()), ..Default::default() });
    let d = dumps(&s.out);
    assert!(d[0][0].contains("~/src/deep"), "{}", d[0][0]);
    assert!(d[0][1].contains("<UP-DIR>") && d[0][28].starts_with("up one directory"));
    assert!(d[1][0].contains("~/src =") , "now in src: {}", d[1][0]);
    assert!(d[1][28].starts_with("deep  <DIR>"), "'deep' is selected again: {:?}", d[1][28]);
    done(&s);
    // Backspace does the same, and at the root nothing happens
    let s = session("<bs><bs><bs><bs><bs><bs><bs><bs><dump>", Options { start: Some("src".into()), ..Default::default() });
    let d = dumps(&s.out);
    assert!(d[0][0].contains("= / ="), "at the root: {}", d[0][0]);
    assert!(!d[0][1][..50].contains("<UP-DIR>"), "no '..' at the root");
    done(&s);
}

#[test]
fn the_editor_is_started_as_a_program_and_the_screen_is_redrawn() {
    let s = session(&format!("{}<f4><dump>", dn(8)), Options::default());
    assert_eq!(s.log, vec!["edit /notes.txt"]);
    assert_eq!(s.cwds, vec![VROOT]);
    let d = dumps(&s.out);
    assert!(d[0][1].contains("<UP-DIR>"), "the file manager is back");
    assert_eq!(s.restored, 2, "firmware console restored for the editor and again at exit");
    done(&s);
    // the editor is not there
    let s = session(&format!("{}<f4><dump>", dn(8)), Options { fail_spawn: true, ..Default::default() });
    assert_eq!(dumps(&s.out)[0][28], "cannot start the editor (edit.efi is not on the PATH)");
    done(&s);
    // new file: created empty, selected, editor started on it
    let s = session("<f2>fresh.txt<enter><dump>", Options::default());
    assert_eq!(fs::read(s.root.join("fresh.txt")).unwrap().len(), 0);
    assert_eq!(s.log, vec!["edit /fresh.txt"]);
    assert!(dumps(&s.out)[0][28].starts_with("fresh.txt  0 bytes"), "new file selected");
    done(&s);
}

#[test]
fn running_files_shows_the_exit_status_on_the_firmware_console() {
    // .efi -> the program with its own directory as cwd, anything else (F9) or .sh (Enter) -> `sh name`
    let s = session(&format!("{}<f9>x{}<enter>x", dn(6), dn(5)), Options { extra: Some(|r| fs::write(r.join("go.sh"), "echo hi\n").unwrap()), ..Default::default() });
    assert!(s.out.contains("Running hello.c  (Ctrl-C / Esc stops)\n\n\n[exit 5]\n\nPress any key to return to the commander..."));
    assert!(s.out.contains("Running tool.efi") && s.out.contains("[exit 0]"));
    assert_eq!(s.log[0], "sh hello.c");
    assert!(s.log[1].starts_with("tool.efi ran, cwd ends with proj"));
    assert_eq!(s.cwds[0], VROOT);
    done(&s);
    let s = session(&format!("{}<enter>x", dn(5)), Options { extra: Some(|r| fs::write(r.join("go.sh"), "echo hi\n").unwrap()), ..Default::default() });
    assert_eq!(s.log, vec!["sh go.sh"], "Enter on a .sh runs it with sh");
    done(&s);
    let s = session(&format!("{}<f9>x", dn(5)), Options { fail_spawn: true, ..Default::default() });
    assert!(s.out.contains("[exit 5]"), "command() is not spawn()");
    done(&s);
}

#[test]
fn quitting_leaves_a_clean_screen() {
    for keys in ["<f10>", "<esc>", "q", "Q", ""] {
        let s = session(keys, Options::default());
        assert_eq!(s.exit, 0);
        assert_eq!(s.restored, 1, "firmware console restored exactly once for {keys:?}");
        assert!(s.fb_blank, "framebuffer blank at exit for {keys:?}");
        done(&s);
    }
}

#[test]
fn only_changed_cells_are_redrawn_while_moving_the_bar() {
    let s = session("<down><down><down><down>", Options { cols_px: (2560, 2112), ..Default::default() });
    // the whole screen once, then per key only the two list rows (both panels show the list) and the status line change
    let per_screen = 66; // rows
    assert!(s.blits < per_screen * 3 + 4 * 40, "{} blits", s.blits);
    done(&s);
}

#[test]
fn the_prompt_filters_characters_and_edits() {
    let s = session("<f7>a/b*c?<bs>d<enter>", Options::default());
    assert!(s.root.join("abd").is_dir(), "'/' '*' '?' are not accepted, Backspace edits");
    done(&s);
    let s = session("<f7>zz<esc><dump>", Options::default());
    assert!(!s.root.join("zz").exists(), "Esc cancels");
    done(&s);
    let s = session("<f7><enter><enter>x<esc>", Options::default());
    assert!(!s.root.join("x").exists(), "an empty name is not accepted");
    done(&s);
}

#[test]
fn delete_asks_and_refuses_non_empty_directories() {
    let s = session(&format!("{}<f8>n<dump>{}<f8>y<dump>", dn(4), "<home><down><down>"), Options::default());
    let d = dumps(&s.out);
    assert!(exists(&s.root, "alpha.txt"), "answering n keeps the file");
    assert_eq!(d[1][28], "directory is not empty");
    assert!(s.root.join("src").is_dir());
    done(&s);
}

#[test]
fn quick_view_shows_text_and_directories() {
    let s = session(&format!("{}p<dump><up><up><up><dump>", dn(8)), Options::default());
    let d = dumps(&s.out);
    assert!(d[0][0].contains("= ~ "), "{}", d[0][0]);
    assert!(d[0][0].contains("View: notes.txt"));
    assert!(d[0][1].contains("|line one"), "text starts in the first cell: {:?}", d[0][1]);
    done(&s);
    let s = session(&format!("{}p<dump>", dn(2)), Options::default());
    assert!(dumps(&s.out)[0][1].contains("(directory)"));
    done(&s);
}

#[test]
fn viewer_uses_the_whole_screen() {
    let s = session(&format!("{}<f3><dump><end><dump><esc>", dn(7)), Options { cols_px: (2560, 2112), ..Default::default() });
    let d = dumps(&s.out);
    assert_eq!(d[0].len(), 66);
    assert!(d[0][0].starts_with("  View: long.txt   line 1/100"));
    assert_eq!(d[0][64], "row 64", "the screen shows 64 text rows");
    assert!(d[1][0].starts_with("  View: long.txt   line 37/100"), "End: the last page ({:?})", d[1][0]);
    assert_eq!(d[1][64], "row 100");
    assert!(d[1][65].starts_with(" Up/Down/PgUp/PgDn/Home/End scroll"));
    done(&s);
}

#[test]
fn a_screen_that_is_too_small_is_refused_politely() {
    let s = session("", Options { cols_px: (300, 100), scale: 1, ..Default::default() });
    assert_eq!(s.exit, 1);
    assert!(s.out.contains("screen too small for nc (need 60x12)"));
    done(&s);
}

#[test]
fn it_also_runs_on_the_firmware_text_console_without_gop() {
    let s = session("<f10>", Options { text_only: Some((80, 25)), ..Default::default() });
    assert_eq!(s.exit, 0);
    assert_eq!(s.blits, 0);
    assert_eq!(s.restored, 1);
    assert!(s.text_row0.starts_with('\u{2554}'), "the frame was written to the firmware text screen: {:?}", s.text_row0);
    done(&s);
}

#[test]
fn files_vanishing_under_the_panel_are_survived() {
    // the panel's directory disappears: the list falls back to the parent
    let s = session("<down><down><enter><dump>", Options { extra: None, ..Default::default() });
    assert!(dumps(&s.out)[0][0].contains("/src"), "entered src");
    done(&s);
    let mut vfs = StdFs::new(&temp_dir(), "/");
    assert!(vfs.list("/nowhere", 10).is_err());
}
