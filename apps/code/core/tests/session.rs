//! The code editor window driven through the fake GUI service: keys, mouse, a temp directory and a canned compiler.
use code_core::app::Target;
use code_core::{error_line, exe_name, CodeApp, Runner};
use nova_clients::run;
use nova_fs::std_fs::StdFs;
use nova_gui::fake::FakeGui;
use nova_gui::{Buffer, Gui, Surface};
use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone)]
struct Fake { cmds: Rc<RefCell<Vec<String>>>, nrc_reply: (i32, String), run_reply: (i32, String) }

impl Runner for Fake {
    fn exec(&mut self, line: &str) -> (i32, Vec<u8>) {
        self.cmds.borrow_mut().push(line.to_string());
        let r = if line.starts_with("nrc ") { &self.nrc_reply } else { &self.run_reply };
        (r.0, r.1.clone().into_bytes())
    }
}

fn fake() -> Fake { Fake { cmds: Rc::new(RefCell::new(Vec::new())), nrc_reply: (0, String::new()), run_reply: (0, "hello from the program\n".into()) } }

fn dir_with(file: &str, text: Option<&str>) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("code-gui-{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::SeqCst)));
    fs::create_dir_all(&dir).unwrap();
    if let Some(t) = text { fs::write(dir.join(file), t).unwrap(); }
    dir
}

/// A started editor and its window; `script` is called with the fake service and the window to queue events.
struct Rig { gui: FakeGui, app: CodeApp<StdFs, Fake>, win: i32, dir: PathBuf, cmds: Rc<RefCell<Vec<String>>> }

fn rig(file: &str, text: Option<&str>, f: Fake) -> Rig {
    let dir = dir_with(file, text);
    let mut gui = FakeGui::new();
    let cmds = f.cmds.clone();
    let app = CodeApp::open(&mut gui, StdFs::new(&dir, "/"), f, file).unwrap();
    let win = gui.first().id;
    Rig { gui, app, win, dir, cmds }
}

impl Rig {
    fn text(&mut self, s: &str) { for c in s.chars() { self.gui.key(self.win, if c == '\n' { '\r' } else { c }); } }
    fn ctrl(&mut self, c: char) { self.gui.key(self.win, ((c as u8 - b'a') + 1) as char); }
    fn f(&mut self, n: u16) { self.gui.scan(self.win, 10 + n); }
    fn click_target(&mut self, t: Target) {
        let r = self.app.target_rect(t);
        self.gui.click(self.win, r.x + r.w / 2, r.y + r.h / 2);
    }
    /// Run the event loop until the queue is empty (the fake service then reports idle and the loop ends).
    fn go(&mut self) { run(&mut self.gui, &mut self.app); }
    fn read(&self, name: &str) -> String { fs::read_to_string(self.dir.join(name)).unwrap_or_default() }
    fn cmds(&self) -> Vec<String> { self.cmds.borrow().clone() }
    fn shot(&mut self) -> Buffer { let mut b = Buffer::new(720, 460); self.app.paint(&mut b); b }
}

fn has_color(b: &Buffer, c: u32) -> bool { b.data().iter().any(|&p| p == c) }

#[test]
fn names_and_error_lines() {
    assert_eq!(exe_name("/demo/hello.rs"), "/demo/hello.efi");
    assert_eq!(exe_name("PRIMES.RS"), "PRIMES.efi");
    assert_eq!(exe_name("notes"), "notes.efi");
    assert_eq!(error_line("nrc: error (line 12, /demo/hello.rs): expected ';'", "/demo/hello.rs", 20), Some(12));
    assert_eq!(error_line("nrc: error (line 3, other.rs): x", "hello.rs", 9), None);
    assert_eq!(error_line("nrc: error: no efi_main", "hello.rs", 9), None);
    assert_eq!(error_line("nrc: error (line 442): wrong number", "hello.rs", 9), None);
    assert_eq!(error_line("nrc: error (line 4): x", "hello.rs", 9), Some(4));
}

#[test]
fn the_window_opens_with_a_title_and_paints_the_ide() {
    let mut r = rig("a.rs", Some("fn main() { let x = 42; } // hi\n"), fake());
    r.gui.push(r.win, nova_gui::Event::Focus(true));
    r.go();
    assert_eq!(r.gui.wins.len(), 0, "the loop ended and the window is gone");
    let b = r.shot();
    assert!(has_color(&b, 0x007ACC), "status bar");
    assert!(has_color(&b, 0x2EA043), "the green Run button");
    assert!(has_color(&b, 0xAF00DB), "keyword colour");
    assert!(has_color(&b, 0x098658), "number colour");
    assert!(has_color(&b, 0x008000), "comment colour");
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn f5_saves_builds_and_runs() {
    let mut r = rig("a.rs", Some("fn main() -> i32 { 0 }\n"), fake());
    r.text("x"); r.f(5); r.ctrl('q'); r.text("n");
    r.go();
    assert_eq!(r.cmds(), vec!["nrc a.rs -o a.efi".to_string(), "a.efi".to_string()]);
    assert!(r.read("a.rs").starts_with("xfn main"), "the edit was saved before the build");
    let out = r.app.output_lines().join("\n");
    assert!(out.contains("hello from the program") && out.contains("[exit status 0]"), "{}", out);
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn the_run_button_does_the_same_as_f5() {
    let mut r = rig("b.rs", Some("fn main() {}\n"), fake());
    r.click_target(Target::Run);
    r.go();
    assert_eq!(r.cmds(), vec!["nrc b.rs -o b.efi".to_string(), "b.efi".to_string()]);
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn the_build_button_builds_only() {
    let mut r = rig("b.rs", Some("fn main() {}\n"), fake());
    r.click_target(Target::Build);
    r.go();
    assert_eq!(r.cmds(), vec!["nrc b.rs -o b.efi".to_string()]);
    assert!(r.app.output_lines().join("").is_empty());
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn build_error_jumps_to_the_line_and_stops() {
    let mut f = fake();
    f.nrc_reply = (1, "nrc: error (line 3, a.rs): expected ';'\n".into());
    let mut r = rig("a.rs", Some("l1\nl2\nl3\nl4\n"), f);
    r.f(5);
    r.go();
    assert_eq!(r.cmds(), vec!["nrc a.rs -o a.efi".to_string()], "no run after a failed build");
    assert_eq!(r.app.cursor_line_col(), (3, 1));
    assert!(r.app.output_lines().join("\n").contains("expected ';'"));
    let b = r.shot();
    assert!(has_color(&b, 0xC42B1C), "the error line is red in the panel");
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn untitled_buffer_asks_for_a_name_on_run() {
    let mut r = rig("", None, fake());
    r.text("fn main(){}"); r.f(5); r.text("t.rs\n");
    r.go();
    assert_eq!(r.cmds(), vec!["nrc t.rs -o t.efi".to_string(), "t.efi".to_string()]);
    assert!(r.read("t.rs").starts_with("fn main(){}#![no_main]"), "untitled starts from the template");
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn auto_indent_and_brace_handling() {
    let mut r = rig("c.rs", Some(""), fake());
    r.text("fn main() {\nlet x = 1;\n}"); r.ctrl('s'); r.ctrl('q');
    r.go();
    assert_eq!(r.read("c.rs"), "fn main() {\n    let x = 1;\n}");
    let mut r2 = rig("d.rs", Some(""), fake());
    r2.text("fn f() {}"); r2.gui.scan(r2.win, 4); r2.text("\nx"); r2.ctrl('s'); r2.ctrl('q');
    r2.go();
    assert_eq!(r2.read("d.rs"), "fn f() {\n    x\n}");
    fs::remove_dir_all(&r.dir).ok();
    fs::remove_dir_all(&r2.dir).ok();
}

#[test]
fn line_commands() {
    let mut r = rig("e.rs", Some("a\nb\n"), fake());
    r.text("\tx"); r.gui.scan(r.win, 5); r.ctrl('t'); r.ctrl('d'); r.gui.scan(r.win, 2); r.ctrl('k'); r.ctrl('u'); r.ctrl('u'); r.ctrl('s'); r.ctrl('q');
    r.go();
    assert_eq!(r.read("e.rs"), "    // xa\n    // xa\nb\nb\n");
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn clicking_the_text_moves_the_cursor() {
    let mut r = rig("f.rs", Some("first\nsecond\nthird\n"), fake());
    r.gui.click(r.win, 100, 24 + 32 + 26 + 5 + 13 + 6);     // the second text line, inside it
    r.gui.push(r.win, nova_gui::Event::Close);
    r.go();
    assert_eq!(r.app.cursor_line_col().0, 2);
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn closing_a_modified_window_asks_and_the_buttons_work() {
    let mut r = rig("g.rs", Some("q\n"), fake());
    r.text("z");
    r.gui.push(r.win, nova_gui::Event::Close);
    r.gui.click(r.win, 500, 79 + 24);                       // the Save button of the confirm box (440 px wide, top right of the text)
    r.go();
    assert_eq!(r.read("g.rs"), "zq\n");
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn quit_keys_discard_and_save() {
    let mut r = rig("h.rs", Some("q\n"), fake());
    r.text("z"); r.ctrl('q'); r.text("n");
    r.go();
    assert_eq!(r.read("h.rs"), "q\n");
    let mut r2 = rig("h.rs", Some("q\n"), fake());
    r2.text("z"); r2.ctrl('q'); r2.text("y");
    r2.go();
    assert_eq!(r2.read("h.rs"), "zq\n");
    fs::remove_dir_all(&r.dir).ok();
    fs::remove_dir_all(&r2.dir).ok();
}

#[test]
fn find_and_goto_use_the_input_box() {
    let mut r = rig("i.rs", Some("alpha\nbeta\ngamma\n"), fake());
    r.ctrl('f'); r.text("gam\n");
    r.go();
    assert_eq!(r.app.cursor_line_col(), (3, 1));
    let mut r2 = rig("i.rs", Some("alpha\nbeta\ngamma\n"), fake());
    r2.ctrl('g'); r2.text("2\n");
    r2.go();
    assert_eq!(r2.app.cursor_line_col(), (2, 1));
    fs::remove_dir_all(&r.dir).ok();
    fs::remove_dir_all(&r2.dir).ok();
}

/// Window pixel at the left edge of text column `col` on text line `line` (the gutter is 46 px wide and the text 4 px further, from y = 82).
fn at(col: i32, line: i32) -> (i32, i32) { (50 + col * 8, 82 + 5 + line * 18 + 6) }

#[test]
fn dragging_selects_and_typing_replaces_the_selection() {
    let mut r = rig("s.rs", Some("hello world\nsecond\n"), fake());
    let (x0, y0) = at(0, 0);
    let (x1, _) = at(5, 0);
    r.gui.press(r.win, x0, y0, 1);
    r.gui.mv(r.win, x1, y0, 1);
    r.gui.release(r.win, x1, y0, 1);
    r.text("X"); r.ctrl('s'); r.ctrl('q');
    r.go();
    assert_eq!(r.read("s.rs"), "X world\nsecond\n");
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn double_click_selects_a_word_and_backspace_deletes_it() {
    let mut r = rig("s.rs", Some("hello world\n"), fake());
    let (x, y) = at(8, 0);
    r.gui.click(r.win, x, y); r.gui.click(r.win, x, y);
    r.gui.key(r.win, '\u{8}'); r.ctrl('s'); r.ctrl('q');
    r.go();
    assert_eq!(r.read("s.rs"), "hello \n");
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn select_all_copy_and_paste() {
    let mut r = rig("s.rs", Some("ab\ncd\n"), fake());
    r.ctrl('a'); r.ctrl('c');
    r.gui.scan(r.win, 3);                                  // Right: the selection collapses to its end
    r.ctrl('v');                                           // pasted at the cursor, after "ab\ncd\n"
    r.ctrl('s'); r.ctrl('q');
    r.go();
    assert_eq!(r.read("s.rs"), "ab\ncd\nab\ncd\n");
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn the_selection_is_painted() {
    let mut r = rig("s.rs", Some("ab\ncd\n"), fake());
    r.gui.key(r.win, '\u{1}');                            // Ctrl-A
    r.gui.push(r.win, nova_gui::Event::Focus(true));
    // drive one event round by hand so the app is still alive for the screenshot
    while let Some(e) = r.gui.poll_event() { nova_clients::Client::event(&mut r.app, &mut r.gui, &e); }
    assert!(r.app.selection().is_some());
    assert!(has_color(&r.shot(), 0xADD6FF), "selected text has the selection colour behind it");
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn the_wheel_scrolls_the_text() {
    let text: String = (1..=100).map(|i| format!("line {}\n", i)).collect();
    let mut r = rig("w.rs", Some(&text), fake());
    r.gui.wheel(r.win, 100, 200, 2);
    r.gui.push(r.win, nova_gui::Event::Close);
    r.go();
    assert_eq!(r.app.top_line(), 6, "three lines a notch");
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn resizing_the_window_repaints_at_the_new_size() {
    let mut r = rig("j.rs", Some("fn main() {}\n"), fake());
    r.gui.user_resize(r.win, 900, 500);
    r.go();
    // the loop drew after the resize event at the new size without panicking; the surface was the new one
    assert!(r.gui.wins.is_empty());
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn a_directory_is_refused() {
    let dir = dir_with("x", None);
    fs::create_dir_all(dir.join("sub")).unwrap();
    let mut gui = FakeGui::new();
    let e = CodeApp::open(&mut gui, StdFs::new(&dir, "/"), fake(), "sub").err().unwrap();
    assert_eq!(e, "that is a directory");
    assert!(gui.wins.is_empty());
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn no_desktop_session_is_reported() {
    let dir = dir_with("x", None);
    let mut gui = FakeGui::new();
    gui.no_desktop = true;
    let e = CodeApp::open(&mut gui, StdFs::new(&dir, "/"), fake(), "").err().unwrap();
    assert!(e.contains("no desktop"), "{}", e);
    fs::remove_dir_all(&dir).ok();
}

#[allow(dead_code)]
fn _unused(_: &mut dyn Gui, _: &mut dyn Surface) {}

#[test]
fn copy_and_cut_go_to_the_system_clipboard() {
    let mut r = rig("s.rs", Some("ab\ncd\n"), fake());
    r.ctrl('a'); r.ctrl('c'); r.ctrl('x');
    r.go();
    assert_eq!(r.gui.clipboard, "ab\ncd\n", "copy and cut of the selection put it on the clipboard");
    assert_eq!(r.app.text(), b"");
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn paste_takes_text_from_another_program() {
    let mut r = rig("s.rs", Some("ab\n"), fake());
    r.gui.clipboard = "XY".into();
    r.ctrl('v');
    r.go();
    assert_eq!(r.app.text(), b"XYab\n");
    fs::remove_dir_all(&r.dir).ok();
}

/// Centre of row `row` of a menu opened at (x, y) (rows are 22 px, separators 7 px, the frame 4 px).
fn menu_row(x: i32, y: i32, seps_before: i32, row: i32) -> (i32, i32) { (x + 20, y + 4 + row * 22 + seps_before * 7 + 11) }

#[test]
fn right_click_menu_copy_fills_the_clipboard() {
    let mut r = rig("s.rs", Some("hello world\n"), fake());
    let (x0, y0) = at(0, 0);
    let (x1, _) = at(5, 0);
    r.gui.press(r.win, x0, y0, 1); r.gui.mv(r.win, x1, y0, 1); r.gui.release(r.win, x1, y0, 1);
    let (mx, my) = (x0 + 12, y0);                // inside the selection: it stays
    r.gui.rclick(r.win, mx, my);
    let (cx, cy) = menu_row(mx, my, 0, 1);       // Copy
    r.gui.click(r.win, cx, cy);
    r.go();
    assert!(r.app.menu_rect().is_none(), "choosing an item closes the menu");
    assert_eq!(r.gui.clipboard, "hello");
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn right_click_menu_is_painted_and_escape_closes_it() {
    let mut r = rig("s.rs", Some("ab\n"), fake());
    let (x, y) = at(0, 0);
    r.gui.rclick(r.win, x, y);
    r.go();
    assert!(r.app.menu_rect().is_some(), "a right click in the text opens the menu");
    assert!(has_color(&r.shot(), 0xBDBDBD), "the menu's shadow is painted");
    let mut r2 = rig("s.rs", Some("ab\n"), fake());
    r2.gui.rclick(r2.win, x, y);
    r2.gui.scan(r2.win, 0x17);                   // Esc
    r2.go();
    assert!(r2.app.menu_rect().is_none());
    fs::remove_dir_all(&r.dir).ok(); fs::remove_dir_all(&r2.dir).ok();
}

#[test]
fn menu_select_all_then_cut() {
    let mut r = rig("s.rs", Some("ab\ncd\n"), fake());
    let (x, y) = at(0, 0);
    r.gui.rclick(r.win, x, y);
    let (ax, ay) = menu_row(x, y, 1, 3);         // Select All (after Cut, Copy, Paste and a separator)
    r.gui.click(r.win, ax, ay);
    r.gui.rclick(r.win, x, y);
    let (cx, cy) = menu_row(x, y, 0, 0);         // Cut
    r.gui.click(r.win, cx, cy);
    r.go();
    assert_eq!(r.gui.clipboard, "ab\ncd\n");
    assert_eq!(r.app.text(), b"");
    fs::remove_dir_all(&r.dir).ok();
}

/// Click a File/Edit/Run bar title, then a row of its drop-down (rows 22 px, separators 7 px, 4 px frame; the menu hangs under the title).
fn bar_click(r: &mut Rig, title_x: i32, seps_before: i32, row: i32) {
    r.gui.click(r.win, title_x, 10);
    r.gui.click(r.win, title_x + 20, 24 + 4 + row * 22 + seps_before * 7 + 11);
}
const FILE_X: i32 = 20;

#[test]
fn file_new_clears_the_buffer_and_save_as_writes_a_new_file() {
    let mut r = rig("old.rs", Some("old text\n"), fake());
    bar_click(&mut r, FILE_X, 0, 0);                    // File > New (nothing unsaved)
    r.text("fn main() {}");
    bar_click(&mut r, FILE_X, 1 + 1, 3);                // File > Save As... (rows: New, Open, sep, Save, Save As)
    r.text("fresh.rs\r");
    r.gui.push(r.win, nova_gui::Event::Close);
    r.go();
    assert_eq!(r.read("fresh.rs"), "fn main() {}");
    assert_eq!(r.read("old.rs"), "old text\n", "the old file is untouched");
    assert_eq!(r.app.file_name(), "fresh.rs");
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn file_new_asks_to_save_a_modified_buffer_first() {
    let mut r = rig("a.rs", Some("a\n"), fake());
    r.text("X");
    bar_click(&mut r, FILE_X, 0, 0);                    // New: the question appears
    r.text("y");                                        // Save, then the buffer is new and empty
    r.go();
    assert_eq!(r.read("a.rs"), "Xa\n");
    assert_eq!(r.app.text(), b"");
    assert_eq!(r.app.file_name(), "");
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn file_open_loads_another_file_and_reports_a_missing_one() {
    let mut r = rig("a.rs", Some("aaa\n"), fake());
    fs::write(r.dir.join("b.rs"), "bbb\n").unwrap();
    bar_click(&mut r, FILE_X, 0, 1);                    // Open...
    r.text("nope.rs\r");
    bar_click(&mut r, FILE_X, 0, 1);
    r.text("b.rs\r");
    r.go();
    assert_eq!(r.app.text(), b"bbb\n");
    assert_eq!(r.app.file_name(), "b.rs");
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn ctrl_o_opens_and_save_as_will_not_overwrite_another_file() {
    let mut r = rig("a.rs", Some("aaa\n"), fake());
    fs::write(r.dir.join("b.rs"), "bbb\n").unwrap();
    bar_click(&mut r, FILE_X, 2, 3);                    // Save As... (rows: New, Open, sep, Save, Save As)
    for _ in 0..4 { r.gui.key(r.win, '\u{8}'); }       // the box starts with the current name "a.rs"
    r.text("b.rs\r");
    r.go();
    assert_eq!(r.read("b.rs"), "bbb\n", "an existing file is not replaced by Save As");
    fs::remove_dir_all(&r.dir).ok();
    let mut r2 = rig("a.rs", Some("aaa\n"), fake());
    r2.ctrl('o'); r2.text("a.rs\r");
    r2.go();
    assert_eq!(r2.app.file_name(), "a.rs");
    fs::remove_dir_all(&r2.dir).ok();
}

#[test]
fn the_menu_bar_switches_menus_and_edit_menu_acts() {
    let mut r = rig("a.rs", Some("abc\n"), fake());
    r.gui.click(r.win, FILE_X, 10);                     // open File
    r.gui.mv(r.win, 64, 10, 0);                         // over Edit: it replaces File
    r.go();
    let m = r.app.bar_menu_rect().expect("a menu is open");
    assert!(m.x > 40, "the Edit menu hangs under its own title: {:?}", m);
    let mut r2 = rig("a.rs", Some("abc\n"), fake());
    r2.gui.click(r2.win, 64, 10);                       // Edit
    r2.gui.click(r2.win, 80, 24 + 4 + 5 * 22 + 2 * 7 + 11);   // rows: Undo Redo | Cut Copy Paste | Select All
    r2.gui.click(r2.win, 64, 10);
    r2.gui.click(r2.win, 80, 24 + 4 + 2 * 22 + 1 * 7 + 11);   // Cut
    r2.go();
    assert_eq!(r2.app.text(), b"");
    fs::remove_dir_all(&r.dir).ok(); fs::remove_dir_all(&r2.dir).ok();
}

#[test]
fn the_window_menu_resizes_the_code_window() {
    let mut r = rig("a.rs", Some("a\n"), fake());
    r.gui.screen = (960, 570);
    // Window is the 4th title; rows: Small, Medium, Large | Fill Screen
    let (tx, row_y) = (170, |row: i32, seps: i32| 24 + 4 + row * 22 + seps * 7 + 11);
    r.gui.click(r.win, tx, 10);
    r.gui.click(r.win, tx + 10, row_y(0, 0));            // Small
    r.go();
    assert_eq!(r.app.window_size(), (480, 300));
    fs::remove_dir_all(&r.dir).ok();
}
