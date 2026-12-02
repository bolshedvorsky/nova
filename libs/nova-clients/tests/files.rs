//! The Files client against a real temporary directory (StdFs) and the fake GUI service.
mod common;
use common::H;
use nova_clients::files::{format_size, Files, Sort};
use nova_clients::Client;
use nova_fs::std_fs::StdFs;
use nova_gui::Surface;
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
fn row(r: i32) -> (i32, i32) { (60 + 181, 24 + 28 + 18 + 2 + r * 16 + 6) }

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
    h.click(20, 24 + 12);                              // the Up button
    assert_eq!(h.app.dir(), "/");
    assert_eq!(h.app.selected().unwrap().name, "Docs");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn header_clicks_sort_by_size_and_type() {
    let root = tree("head");
    let mut h = harness(&root);
    let w = 740 - 16;
    h.click(w - 104 - 84 + 10, 24 + 28 + 9);                // Size header
    assert_eq!(h.app.sort(), Sort::Size);
    assert_eq!(names(&h), ["apps", "Docs", "Alpha.c", "zeta.txt", "big.wad"], "folders first, then by size");
    h.click(w - 104 + 10, 24 + 28 + 9);                     // Type header: by extension
    assert_eq!(h.app.sort(), Sort::Kind);
    assert_eq!(names(&h)[2..], ["Alpha.c", "zeta.txt", "big.wad"], "by extension: c, txt, wad");
    h.click(181 + 10, 24 + 28 + 9);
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
    assert_eq!(h.gui.launched, [("/bin/edit".to_string(), "edit /Alpha.c".to_string(), 0)], "text files open in the windowed editor");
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
    h.click(m.x + 20, m.y + 4 + 6 * 22 + 3 * 7 + 11);   // Open, Cut, Copy, Paste, Rename, Delete, Copy Path
    assert!(h.app.menu_rect().is_none());
    assert_eq!(h.gui.clipboard, "/Alpha.c");
    h.rclick(x, y);
    let m = h.app.menu_rect().unwrap();
    h.click(m.x + 20, m.y + 4 + 7 * 22 + 3 * 7 + 11);   // Copy Name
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

/// Click row `row` (0-based, separators not counted) of the context menu opened at the current pointer position.
fn ctx(h: &mut H<Files<StdFs>>, x: i32, y: i32, seps: i32, row: i32) {
    h.rclick(x, y);
    let m = h.app.menu_rect().expect("context menu");
    h.click(m.x + 20, m.y + 4 + row * 22 + seps * 7 + 11);
}

#[test]
fn new_file_and_new_folder_are_created_on_the_disk() {
    let root = tree("new");
    let mut h = harness(&root);
    h.key('\u{e}');                                    // Ctrl-N
    h.text("notes.txt\r");
    assert!(root.join("notes.txt").is_file());
    assert_eq!(h.app.selected().unwrap().name, "notes.txt");
    assert_eq!(h.app.status(), "Created notes.txt");
    h.key('\u{e}'); h.text("notes.txt\r");
    assert!(h.app.status().contains("already exists"), "{}", h.app.status());
    h.key('\u{e}'); h.text("a/b\r");                   // a name box does not let a separator be typed
    assert!(root.join("ab").is_file(), "the slash was dropped while typing");
    let (x, y) = row(0);
    ctx(&mut h, x, y, 4, 9);                           // context menu > New Folder (9 rows and 4 separators before it)
    h.text("proj\r");
    assert!(root.join("proj").is_dir());
    assert!(h.app.entries().iter().any(|e| e.name == "proj" && e.is_dir));
    assert!(h.gui.console.is_empty());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn rename_and_delete_with_confirmation() {
    let root = tree("rd");
    let mut h = harness(&root);
    h.scan(2); h.scan(2);                              // Alpha.c
    h.scan(12);                                        // F2
    for _ in 0..7 { h.key('\u{8}'); }                 // clear "Alpha.c" in the box
    h.text("Beta.c\r");
    assert!(root.join("Beta.c").is_file() && !root.join("Alpha.c").exists());
    assert_eq!(h.app.selected().unwrap().name, "Beta.c");
    h.scan(8);                                         // Del: the question
    h.scan(0x17);                                      // Esc: no
    assert!(root.join("Beta.c").exists());
    h.scan(8); h.text("y");
    assert!(!root.join("Beta.c").exists());
    assert!(h.app.status().starts_with("Deleted"));
    // a folder with something in it is refused; an empty one goes
    h.scan(1);                                         // up to a folder: apps (not empty)
    let (x, y) = row(0);
    h.click(x, y);
    h.scan(8); h.key('\r');
    assert!(root.join("apps").exists(), "{}", h.app.status());
    assert!(h.app.status().contains("not empty"), "{}", h.app.status());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn copy_paste_makes_a_copy_and_cut_paste_moves_into_a_folder() {
    let root = tree("cp");
    let mut h = harness(&root);
    h.scan(2); h.scan(2);                              // Alpha.c
    h.key('\u{3}'); h.key('\u{16}');                  // Ctrl-C, Ctrl-V in the same folder
    assert_eq!(std::fs::read(root.join("Alpha copy.c")).unwrap(), b"int main(){}");
    h.key('\u{16}');
    assert!(root.join("Alpha copy 2.c").is_file(), "pasting again picks the next free name");
    // cut Alpha.c, go into Docs, paste: it moves
    let root2 = tree("cut");
    let mut h2 = harness(&root2);
    h2.scan(2); h2.scan(2);
    h2.key('\u{18}');                                  // Ctrl-X on Alpha.c
    h2.scan(1);                                        // Docs
    h2.key('\r');                                      // enter Docs
    h2.key('\u{16}');
    assert!(root2.join("Docs/Alpha.c").is_file() && !root2.join("Alpha.c").exists());
    h2.key('\u{16}');
    assert!(h2.app.status().contains("Nothing to paste"), "{}", h2.app.status());
    let _ = std::fs::remove_dir_all(root); let _ = std::fs::remove_dir_all(root2);
}

#[test]
fn the_file_menu_bar_creates_a_folder() {
    let root = tree("bar");
    let mut h = harness(&root);
    h.click(20, 10);                                   // File
    assert!(h.app.bar_menu_rect().is_some());
    h.click(40, 24 + 4 + 22 + 11);                     // New Folder
    h.text("fresh\r");
    assert!(root.join("fresh").is_dir());
    h.click(20, 10);
    h.click(40, 24 + 4 + 2 * 22 + 7 + 11 + 66);        // Close (rows: New File, New Folder | Open, Rename, Delete | Close)
    assert!(h.app.done());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn the_window_menu_resizes_the_window() {
    let root = tree("size");
    let mut h = harness(&root);
    h.gui.screen = (960, 570);
    let t = |h: &mut H<Files<StdFs>>, row: i32, seps: i32| {
        h.click(160, 10);                              // Window (4th title)
        h.click(170, 24 + 4 + row * 22 + seps * 7 + 11);
    };
    t(&mut h, 0, 0);                                   // Small
    let s = &h.gui.first().buf;
    assert_eq!((s.width(), s.height()), (480, 300), "small");
    t(&mut h, 2, 0);                                   // Large: 80% of the screen
    let s = &h.gui.first().buf;
    assert_eq!((s.width(), s.height()), (960 * 4 / 5 - 8, 570 * 4 / 5 - 26));
    t(&mut h, 3, 1);                                   // Fill Screen
    let w = h.gui.first();
    assert_eq!((w.buf.width(), w.buf.height(), w.x, w.y), (952, 544, 0, 0));
    let _ = std::fs::remove_dir_all(root);
}

// ---- the folder tree on the left
/// Client coordinates of tree row `r`: (the box of a folder at `depth`, its name).
fn trow(r: i32, depth: i32) -> ((i32, i32), (i32, i32)) { let y = 24 + 28 + 3 + r * 16 + 6; ((4 + depth * 12 + 4, y), (60 + depth * 12, y)) }

fn tpaths(h: &H<Files<StdFs>>) -> Vec<(String, i32, bool)> { h.app.tree().iter().map(|n| (n.path.clone(), n.depth, n.open)).collect() }

#[test]
fn the_tree_starts_at_the_root_and_shows_its_folders() {
    let root = tree("tree");
    let h = harness(&root);
    assert_eq!(h.app.dir(), "/", "Files always starts at /");
    assert_eq!(tpaths(&h), [("/".to_string(), 0, true), ("/apps".to_string(), 1, false), ("/Docs".to_string(), 1, false)]);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn clicking_a_tree_folder_shows_its_contents_and_the_box_expands_it() {
    let root = tree("treeclick");
    let mut h = harness(&root);
    let (_, name) = trow(2, 1);                         // Docs
    h.click(name.0, name.1);
    assert_eq!(h.app.dir(), "/Docs");
    assert_eq!(names(&h), ["inner"]);
    assert_eq!(h.gui.win(h.win()).unwrap().title, "Files - /Docs");
    assert_eq!(tpaths(&h).last().unwrap(), &("/Docs/inner".to_string(), 2, false), "the current folder is opened in the tree");
    let (boxp, _) = trow(1, 1);                         // the box of apps: expands without leaving /Docs
    h.click(boxp.0, boxp.1);
    assert_eq!(h.app.dir(), "/Docs");
    assert!(tpaths(&h).contains(&("/apps".to_string(), 1, true)));
    h.click(boxp.0, boxp.1);                            // and collapses again
    assert!(tpaths(&h).contains(&("/apps".to_string(), 1, false)));
    let (rootbox, _) = trow(0, 0);
    h.click(rootbox.0, rootbox.1);                      // / holds the current folder: it stays open
    assert!(tpaths(&h)[0].2);
    h.click(60, 24 + 28 + 3 + 6);                       // the name "/" shows the root again
    assert_eq!(h.app.dir(), "/");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn navigating_in_the_list_keeps_the_tree_in_step() {
    let root = tree("treesync");
    let mut h = harness(&root);
    h.key('\u{d}');                                     // into apps
    assert!(tpaths(&h).iter().any(|t| t.0 == "/apps" && t.2));
    h.key('\u{8}');
    assert_eq!(h.app.dir(), "/");
    let _ = std::fs::remove_dir_all(root);
}
