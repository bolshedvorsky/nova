//! The C editor's scripted sessions (tests/run_edit_tests.sh, run_edit_posix_tests.sh) replayed on the Rust port with the
//! same keys, the same 100x30 screen and fixture files, compared with the same golden files byte for byte.
mod common;
use common::*;
use redit_core::Style::{Edit, Nano};

#[test]
fn key_style_sessions_match_edit_expected() {
    let mut o = String::new();
    o += &session("edit: cut, paste, find, goto, tab, auto-indent", "<f6><down><f7><^f>two<enter>X<^g>2<enter><tab><enter>Z<^s><^q>", Edit, &["notes.txt"]);
    o += &session("edit: discard", "ZZZ<esc>n", Edit, &["notes.txt"]);
    o += &session("edit: new file never saved", "abc<esc>n", Edit, &["brandnew.txt"]);
    o += &session("edit: undo (Ctrl-Z) and redo (F12)", "abc<^z>X<^z><f12><^s><^q>", Edit, &["notes.txt"]);
    o += &session("nano: cut two lines, paste twice, write out", "<^k><^k><^u><^u><^o><enter><^x>", Nano, &["notes.txt"]);
    o += &session("nano: type, undo, type", "abc<^z>X<^o><enter><^x>", Nano, &["notes.txt"]);
    o += &session("nano: undo then redo", "abc<^z><f12><^o><enter><^x>", Nano, &["notes.txt"]);
    o += &session("nano: replace all", "<^\\>two<enter>2<enter>a<^o><enter><^x>", Nano, &["notes.txt"]);
    o += &session("nano: where is", "<^w>two<enter>X<^o><enter><^x>", Nano, &["notes.txt"]);
    o += &session("nano: read file", "<^r>hello.c<enter><^o><enter><^x>", Nano, &["notes.txt"]);
    o += &session("nano: exit and discard", "ZZZ<^x>n", Nano, &["notes.txt"]);
    o += &session("nano: exit and save", "ZZZ<^x>y<enter>", Nano, &["notes.txt"]);
    o += &session("nano: save as", "Q<^o><bs><bs><bs><bs><bs><bs><bs><bs><bs>new.txt<enter><^x>", Nano, &["notes.txt", "new.txt"]);
    o += &session("nano: backspace/delete merge into one undo", "abc<bs><bs><^z>x<^o><enter><^x>", Nano, &["notes.txt"]);
    o += &session("nano: go to line, cur pos", "<^_>2<enter>Q<^o><enter><^x>", Nano, &["notes.txt"]);
    compare(&o, &golden("edit.expected"));
}

#[test]
fn file_sessions_match_edit_posix_expected() {
    let b = bs(100);
    let mut o = String::new();
    o += &session("edit: a new file is created by its first save", "hello<enter>world<^s><^q>", Edit, &["fresh.txt"]);
    o += &session("edit: a new file in a missing directory cannot be started", "abc<^s><^q>", Edit, &["nodir/x.txt"]);
    o += &session("edit: a directory cannot be edited", "abc", Edit, &["src"]);
    o += &session("edit: a file over 256 KB is refused", "abc", Edit, &["huge.bin"]);
    o += &session("edit: saving a new file leaves the other files alone", "x<^s><^q>", Edit, &["fresh.txt", "notes.txt"]);
    o += &session("edit: save changes on quit (y) writes the file", "ZZ<esc>y", Edit, &["notes.txt"]);
    o += &session("nano: a new file shows New File / New Buffer, ^O names it", "<dump>text<^o><enter><^x>", Nano, &["fresh.txt"]);
    o += &session("nano: save as a new name keeps editing that one", &format!("Q<^o>{b}copy.txt<enter>R<^o><enter><^x>"), Nano, &["notes.txt", "copy.txt"]);
    o += &session("nano: save as over an existing file asks first (n cancels)", &format!("Q<^o>{b}hello.c<enter>n<esc><^x>n"), Nano, &["notes.txt", "hello.c"]);
    o += &session("nano: save as over an existing file asks first (y overwrites)", &format!("Q<^o>{b}hello.c<enter>y<^x>"), Nano, &["notes.txt", "hello.c"]);
    o += &session("nano: save as onto a directory is refused", &format!("Q<^o>{b}src<enter><dump><^x>n"), Nano, &["notes.txt"]);
    o += &session("nano: save as into a missing directory is refused", &format!("Q<^o>{b}nodir/a.txt<enter><dump><^x>n"), Nano, &["notes.txt"]);
    o += &session("nano: insert a file that is too large is refused", "<^r>huge.bin<enter><dump><^x>", Nano, &["notes.txt"]);
    o += &session("nano: insert a file that does not exist is refused", "<^r>nothing.txt<enter><dump><^x>", Nano, &["notes.txt"]);
    o += &session("nano: a file longer than the screen: page down twice, then page up", "<pgdn><pgdn><dump><pgup><pgup><pgup><dump><^x>", Nano, &["long.txt"]);
    o += &session("nano: a file longer than the screen: go to line 90 and edit it", "<^_>90<enter>X<dump><^o><enter><^x>", Nano, &["long.txt"]);
    o += &session("edit: a file longer than the screen: End of file via go to line, edit, save", "<^g>100<enter><end>!<^s><^q>", Edit, &["long.txt"]);
    compare(&o, &golden("edit_posix.expected"));
}

#[test]
fn case_insensitive_sessions_match_edit_case_expected() {
    let b = bs(100);
    let mut o = String::new();
    o += &session("case-insensitive: a name in another letter case opens the same file", "X<^s><^q>", Edit, &["NOTES.TXT", "notes.txt"]);
    o += &session("case-insensitive: save as the same name in another case does not ask to overwrite", &format!("Q<^o>{b}NOTES.TXT<enter><^x>"), Nano, &["notes.txt"]);
    o += &session("case-insensitive: save as another file differing only in case asks", &format!("Q<^o>{b}HELLO.C<enter>y<^x>"), Nano, &["notes.txt", "hello.c"]);
    compare(&o, &golden("edit_case.expected"));
}
