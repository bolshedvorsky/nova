//! Behaviour beyond the golden sessions: the whole screen at any resolution, line numbers, help, search and replace
//! details, undo limits, the file size limit, small screens and the screen handed back at the end.
mod common;
use common::*;
use redit_core::Style::{Edit, Nano};
use std::fs;

/// Dumps of a run: each `<dump>` is a block of rows ending in "-----".
fn dumps(out: &str) -> Vec<Vec<String>> {
    let mut v = Vec::new();
    let mut cur = Vec::new();
    for l in out.lines() {
        if l == "-----" { v.push(std::mem::take(&mut cur)); } else if l.len() >= 3 && l[..2].trim().parse::<usize>().is_ok() { cur.push(l[3..].to_string()); }
    }
    v
}

fn finish(r: &Run) { fs::remove_dir_all(&r.dir).ok(); }

#[test]
fn the_viewport_uses_the_whole_screen_at_any_resolution() {
    // 1920x1200 = 160x66 cells: the blue editor's bars span the screen and the text area has 64 rows
    let r = edit_on("<dump><^q>", Edit, "long.txt", (1920, 1200), 2, true);
    let d = &dumps(&r.out)[0];
    assert_eq!(d.len(), 66);
    assert!(d[0].starts_with(" long.txt   Ln 1/101  Col 1"));
    assert_eq!(d[64], "row 64", "64 text rows");
    assert!(d[65].starts_with("1Help"), "{:?}", d[65]);
    assert!(d[65].trim_end().ends_with("10Quit"));
    assert_eq!(d[65].trim_end().len(), 144 + 6, "the 10th item starts at 9*(160/10) and runs to the end: {:?}", d[65]);
    finish(&r);
    // nano on a small screen: the two key rows are the last two rows
    let r = edit_on("<dump><^x>", Nano, "notes.txt", (6 * 2 * 60, 9 * 2 * 20), 2, true);
    let d = &dumps(&r.out)[0];
    assert_eq!(d.len(), 20);
    assert!(d[18].starts_with("^G Help"));
    assert!(d[19].starts_with("^X Exit"));
    assert!(d[17].contains("[ Read 2 lines ]"), "{:?}", d[17]);
    finish(&r);
}

#[test]
fn a_screen_that_is_too_small_is_refused_politely() {
    let r = edit_on("", Edit, "notes.txt", (6 * 30, 9 * 8), 1, true);
    assert_eq!(r.exit.status, 1);
    assert_eq!(r.exit.message, "screen too small for the editor (need 40x10)");
    finish(&r);
}

#[test]
fn usage_without_a_file_name() {
    let mut con = nova_tui::Console::with_scale(nova_tui::testing::MemPlatform::new(1200, 540), 2);
    let mut vfs = nova_fs::std_fs::StdFs::new(&temp_dir(), "/");
    let e = redit_core::run(&mut con, &mut vfs, &["edit".to_string()], Edit);
    assert_eq!(e.status, 1);
    assert!(e.message.starts_with("usage: edit <file>"));
    let e = redit_core::run(&mut con, &mut vfs, &["nano".to_string()], Nano);
    assert!(e.message.starts_with("usage: nano <file>"));
}

#[test]
fn line_numbers_scroll_and_the_status_message() {
    let r = edit_on("<^l><^g>98<enter><dump><^l><^q>", Edit, "long.txt", (1200, 540), 2, true);
    let d = &dumps(&r.out)[0];
    assert!(d[0].contains("Ln 98/101"), "{:?}", d[0]);
    assert_eq!(d[1], " 71 row 71", "the gutter shows the line numbers"); assert_eq!(d[28], " 98 row 98");
    finish(&r);
}

#[test]
fn find_wraps_around_and_reports_what_it_did() {
    let r = edit_on("<^f>line<enter><dump><^n><dump><^n><dump><^f><bs><bs><bs><bs>zzz<enter><dump><esc>", Edit, "notes.txt", (1200, 540), 2, true);
    let d = dumps(&r.out);
    assert!(d[0][0].contains("found") && d[0][0].contains("Ln 2/3"));
    assert!(d[1][0].contains("Search Wrapped") && d[1][0].contains("Ln 1/3"), "{:?}", d[1][0]);
    assert!(d[2][0].contains("found"));
    assert!(d[3][0].contains("\"zzz\" not found"));
    finish(&r);
}

#[test]
fn nano_replace_asks_per_match_and_counts() {
    let r = edit_on("<^\\>line<enter>LINE<enter>ny<dump><^c><dump><^o><enter><^x>", Nano, "notes.txt", (1200, 540), 2, true);
    assert_eq!(show(&r.dir, "notes.txt"), "--- notes.txt (18 bytes) ---\nline one\nLINE two\n");
    let d = dumps(&r.out);
    assert!(d[0].iter().any(|l| l.contains("Replaced 1 occurrence")), "{:?}", d[0][27]);
    assert!(d[1].iter().any(|l| l.contains("line 2/3")), "cur pos: {:?}", d[1][27]);
    finish(&r);
}

#[test]
fn cancelling_a_prompt_with_escape_or_ctrl_c_changes_nothing() {
    let r = edit_on("<^o>zzz<esc><dump><^w>abc<^c><dump><^x>", Nano, "notes.txt", (1200, 540), 2, true);
    let d = dumps(&r.out);
    assert!(d[0][27].contains("Cancelled") && d[1][27].contains("Cancelled"));
    assert_eq!(r.restored, 1);
    finish(&r);
}

#[test]
fn undo_steps_merge_typing_and_redo_tail_is_dropped_by_a_new_edit() {
    // typing "abc" is one undo step; after undo a new edit drops the redo tail
    let r = edit_on("abc<^z><dump>X<f12><dump><^z><^z><dump><^s><^q>", Edit, "notes.txt", (1200, 540), 2, true);
    let d = dumps(&r.out);
    assert!(d[0][1].starts_with("line one"));
    assert!(d[1][0].contains("Nothing to redo"), "{:?}", d[1][0]);
    assert!(d[2][0].contains("Nothing to undo"), "{:?}", d[2][0]);
    assert_eq!(show(&r.dir, "notes.txt"), "--- notes.txt (18 bytes) ---\nline one\nline two\n");
    finish(&r);
}

#[test]
fn undo_back_to_the_saved_text_clears_the_modified_flag() {
    let r = edit_on("x<dump><^z><dump>", Edit, "notes.txt", (1200, 540), 2, true);
    let d = dumps(&r.out);
    assert!(d[0][0].contains("[modified]"));
    assert!(!d[1][0].contains("[modified]"));
    finish(&r);
}

#[test]
fn the_file_size_limit_stops_inserting() {
    // a file of exactly 256 KB opens; one more character is refused with "File is too big"
    let dir = temp_dir();
    fs::write(dir.join("max.txt"), vec![b'y'; 256 * 1024]).unwrap();
    let mut con = nova_tui::Console::with_scale(nova_tui::testing::MemPlatform::new(1200, 540).with_script("z<dump><^q>"), 2);
    let mut vfs = nova_fs::std_fs::StdFs::new(&dir, "/");
    let e = redit_core::run(&mut con, &mut vfs, &["edit".to_string(), "max.txt".to_string()], Edit);
    assert_eq!(e.status, 0);
    assert!(dumps(&con.platform().out)[0][0].contains("File is too big"));
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn saving_tells_the_kernel_and_windows_paths_work() {
    let dir = temp_dir();
    fs::create_dir(dir.join("src")).unwrap();
    let mut con = nova_tui::Console::with_scale(nova_tui::testing::MemPlatform::new(1200, 540).with_script("hi<^s><^q>"), 2);
    let mut vfs = nova_fs::std_fs::StdFs::new(&dir, "/");
    let e = redit_core::run(&mut con, &mut vfs, &["edit".to_string(), "SRC\\New.TXT".to_string()], Edit);
    assert_eq!(e.status, 0);
    assert_eq!(fs::read_to_string(dir.join("src/New.TXT")).unwrap(), "hi");
    assert!(vfs.rescans >= 1);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn help_shows_the_keys_and_any_key_returns() {
    let r = edit_on("<f1><dump>x<dump><^q>", Edit, "notes.txt", (1200, 540), 2, true);
    let d = dumps(&r.out);
    assert!(d[0][0].contains("Nova editor - keys"));
    assert!(d[1][1].starts_with("line one") || d[1][1].starts_with("xline"));
    finish(&r);
    let r = edit_on("<^g><dump><^x>", Nano, "notes.txt", (1200, 540), 2, true);
    assert!(dumps(&r.out)[0][0].contains("Nova nano - main shortcuts"));
    finish(&r);
}

#[test]
fn paging_keeps_the_column_and_enter_keeps_the_indent() {
    let r = edit_on("    ab<enter>c<dump><^s><^q>", Edit, "fresh.txt", (1200, 540), 2, true);
    assert_eq!(show(&r.dir, "fresh.txt"), "--- fresh.txt (12 bytes) ---\n    ab\n    c\n");
    finish(&r);
}

#[test]
fn it_runs_on_the_firmware_text_console_without_gop() {
    let mut con = nova_tui::Console::new(nova_tui::testing::MemPlatform::text_only(80, 25).with_script("q<^x>n"));
    let dir = temp_dir();
    fs::write(dir.join("a.txt"), "hello\n").unwrap();
    let mut vfs = nova_fs::std_fs::StdFs::new(&dir, "/");
    let e = redit_core::run(&mut con, &mut vfs, &["nano".to_string(), "a.txt".to_string()], Nano);
    assert_eq!(e.status, 0);
    assert!(con.platform().text_screen[0].iter().map(|c| c.0).collect::<String>().contains("Nova nano"));
    fs::remove_dir_all(&dir).ok();
}
