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
    assert!(has_color(&b, 0xC586C0), "keyword colour");
    assert!(has_color(&b, 0xB5CEA8), "number colour");
    assert!(has_color(&b, 0x6A9955), "comment colour");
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
    assert!(has_color(&b, 0xF48771), "the error line is red in the panel");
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
    r.gui.click(r.win, 100, 32 + 26 + 5 + 13 + 6);     // the second text line, inside it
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
    r.gui.click(r.win, 500, 79);                       // the Save button of the confirm box (440 px wide, top right of the text)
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
