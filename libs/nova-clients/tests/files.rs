//! The Files client against a real temporary directory (StdFs) and the fake GUI service.
mod common;
use common::H;
use nova_clients::files::{format_size, Files, Sort};
use nova_clients::Client;
use nova_fs::std_fs::StdFs;
use std::path::PathBuf;

fn tree(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("nova-files-{}-{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("apps")).unwrap();
    std::fs::create_dir_all(root.join("Docs/inner")).unwrap();
    std::fs::write(root.join("zeta.txt"), vec![b'x'; 3000]).unwrap();
    std::fs::write(root.join("Alpha.c"), b"int main(){}").unwrap();
    std::fs::write(root.join("apps/calc.efi"), b"MZ").unwrap();
    std::fs::write(root.join("big.wad"), vec![0u8; 2_000_000]).unwrap();
    root
}

fn harness(root: &PathBuf) -> H<Files<StdFs>> {
    let root = root.clone();
    H::new(move |gui| Files::open(gui, StdFs::new(&root, "/")).unwrap())
}

fn names(h: &H<Files<StdFs>>) -> Vec<String> { h.app.entries().iter().map(|e| e.name.clone()).collect() }
/// Client coordinates of list row `r` (first column).
fn row(r: i32) -> (i32, i32) { (60, 28 + 18 + 2 + r * 16 + 6) }

#[test]
fn folders_come_first_then_names_case_insensitively() {
    let root = tree("sort");
    let h = harness(&root);
    assert_eq!(names(&h), ["apps", "Docs", "Alpha.c", "big.wad", "zeta.txt"]);
    assert_eq!(h.app.dir(), "/");
    assert_eq!(h.app.selected().unwrap().name, "apps");
    assert_eq!(h.app.status(), "");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn enter_opens_folders_and_backspace_goes_up_selecting_where_we_came_from() {
    let root = tree("nav");
    let mut h = harness(&root);
    h.key('\r');                                       // "apps" is selected
    assert_eq!(h.app.dir(), "/apps");
    assert_eq!(names(&h), ["calc.efi"]);
    h.key('\u{8}');
    assert_eq!(h.app.dir(), "/");
    assert_eq!(h.app.selected().unwrap().name, "apps");
    h.key('\u{8}');                                    // at the root: nothing happens
    assert_eq!(h.app.dir(), "/");
    assert_eq!(h.gui.win(h.win()).unwrap().title, "Files - /");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn double_click_opens_and_the_up_button_returns() {
    let root = tree("click");
    let mut h = harness(&root);
    let (x, y) = row(1);                               // Docs
    h.click(x, y);
    assert_eq!(h.app.selected().unwrap().name, "Docs");
    assert_eq!(h.app.dir(), "/", "one click only selects");
    h.click(x, y);                                     // same service time: a double click
    assert_eq!(h.app.dir(), "/Docs");
    assert_eq!(names(&h), ["inner"]);
    h.click(20, 12);                                   // the Up button
    assert_eq!(h.app.dir(), "/");
    assert_eq!(h.app.selected().unwrap().name, "Docs");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn header_clicks_sort_by_size_and_type() {
    let root = tree("head");
    let mut h = harness(&root);
    let w = 560 - 16;
    h.click(w - 104 - 84 + 10, 28 + 9);                // Size header
    assert_eq!(h.app.sort(), Sort::Size);
    assert_eq!(names(&h), ["apps", "Docs", "Alpha.c", "zeta.txt", "big.wad"], "folders first, then by size");
    h.click(w - 104 + 10, 28 + 9);                     // Type header: by extension
    assert_eq!(h.app.sort(), Sort::Kind);
    assert_eq!(names(&h)[2..], ["Alpha.c", "zeta.txt", "big.wad"], "by extension: c, txt, wad");
    h.click(10, 28 + 9);
    assert_eq!(h.app.sort(), Sort::Name);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn files_go_to_the_program_that_handles_them() {
    let root = tree("open");
    let mut h = harness(&root);
    h.scan(2); h.scan(2);                              // down to Alpha.c
    h.key('\r');
    assert!(h.gui.console.is_empty());
    assert_eq!(h.gui.launched, [("/apps/edit".to_string(), "edit /Alpha.c".to_string(), 0)], "text files open in the windowed editor");
    // calc.efi is launched as a client window
    let mut h2 = harness(&root);
    h2.key('\r');                                      // into /apps
    h2.key('\r');                                      // calc.efi
    assert_eq!(h2.gui.launched.len(), 1);
    assert!(h2.gui.launched[0].0.ends_with("/apps/calc.efi"), "{:?}", h2.gui.launched);
    // a data file is not opened
    let mut h3 = harness(&root);
    h3.text("b"); h3.key('\r');
    assert!(h3.app.status().contains("no program"), "{}", h3.app.status());
    assert!(h3.gui.console.is_empty());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn keys_scroll_select_and_type_ahead() {
    let root = tree("keys");
    for i in 0..40 { std::fs::write(root.join(format!("file{:02}.txt", i)), b"x").unwrap(); }
    let mut h = harness(&root);
    assert_eq!(h.app.entries().len(), 45);
    h.scan(6);                                         // End
    assert_eq!(h.app.selected().unwrap().name, "zeta.txt");
    h.scan(5);                                         // Home
    assert_eq!(h.app.selected().unwrap().name, "apps");
    h.scan(10);                                        // PgDn moves by a page
    assert!(h.app.selected().unwrap().name.starts_with("file") || h.app.selected().unwrap().name.starts_with("Alpha"));
    h.text("z");
    assert_eq!(h.app.selected().unwrap().name, "zeta.txt");
    h.scan(15);                                        // F5 keeps the selection
    assert_eq!(h.app.selected().unwrap().name, "zeta.txt");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn painting_survives_any_window_size_and_closing_ends_the_client() {
    let root = tree("paint");
    let mut h = harness(&root);
    for (w, hh) in [(560, 340), (120, 80), (30, 30), (800, 500)] {
        let win = h.win();
        nova_gui::Gui::resize_window(&mut h.gui, win, w, hh);
        h.pump();
        assert!(!h.app.dirty());
    }
    let mut b = nova_gui::Buffer::new(560, 340);
    h.app.paint(&mut b);
    assert_ne!(b.get(10, 100), 0, "something is drawn");
    let win = h.win();
    h.gui.push(win, nova_gui::Event::Close);
    h.pump();
    assert!(h.app.done());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn sizes_are_formatted_like_the_explorer() {
    assert_eq!(format_size(12), "12 B");
    assert_eq!(format_size(3000), "3 KB");
    assert_eq!(format_size(2_000_000), "2 MB");
}

#[test]
fn right_click_selects_the_row_and_the_menu_copies_its_path() {
    let root = tree("menu");
    let mut h = harness(&root);
    let (x, y) = row(2);                                // Alpha.c
    h.rclick(x, y);
    assert_eq!(h.app.selected().unwrap().name, "Alpha.c", "a right click selects the row under the pointer");
    let m = h.app.menu_rect().expect("the menu is open");
    h.click(m.x + 20, m.y + 4 + 22 + 7 + 11);           // Open, separator, Copy Path
    assert!(h.app.menu_rect().is_none());
    assert_eq!(h.gui.clipboard, "/Alpha.c");
    h.rclick(x, y);
    let m = h.app.menu_rect().unwrap();
    h.click(m.x + 20, m.y + 4 + 2 * 22 + 7 + 11);       // Copy Name
    assert_eq!(h.gui.clipboard, "Alpha.c");
    h.rclick(x, y);
    let m = h.app.menu_rect().unwrap();
    h.click(m.x + 20, m.y + 4 + 11);                    // Open: the text editor starts
    assert_eq!(h.gui.launched.len(), 1);
    h.rclick(x, y);
    h.click(2, 2);                                      // a click elsewhere dismisses it
    assert!(h.app.menu_rect().is_none());
    let _ = std::fs::remove_dir_all(root);
}
