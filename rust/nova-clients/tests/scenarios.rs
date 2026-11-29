//! The C GUI scenarios (tests/cases/gui_*.in) replayed against the Rust clients on the fake GUI service, plus keyboard and
//! mouse sessions for every client. The golden files of the C tests are the oracle wherever the scenario involves only the client.
mod common;
use common::script::{self, Tok};
use common::*;
use nova_clients::calc::Calc;
use nova_clients::clock::Clock;
use nova_clients::logwin::LogWin;
use nova_clients::progman::{ProgMan, D_ABOUT, D_EXIT, D_NONE, D_RUN};
use nova_clients::terminal::Terminal;
use nova_clients::{run, Client};
use nova_gui::fake::{FakeGui, FakeHost, FakeLog};
use nova_gui::{ic, Event, Gui, C_BLACK};

fn case(name: &str) -> String {
    std::fs::read_to_string(format!("{}/../../tests/cases/{}", env!("CARGO_MANIFEST_DIR"), name)).unwrap()
}

// ---------------------------------------------------------------- Program Manager
type Pm = H<ProgMan<FakeHost>>;

fn pm_with(ini: Option<&str>) -> Pm {
    H::new(|g| {
        let mut host = FakeHost::new();
        if let Some(t) = ini { host.files.insert("/progman.ini".into(), t.as_bytes().to_vec()); }
        ProgMan::open(g, host).unwrap()
    })
}

/// A `<state>` block as the C harness prints it for Program Manager alone (without the time stamp).
fn pm_state(h: &Pm) -> Vec<String> {
    let mut v = vec![format!("state: {}", h.app.state_line())];
    for l in h.app.group_lines() { v.push(format!("  {}", l)); }
    v.push(format!("  calc=\"0\" mem=0 auto={} clock=10:09:30", h.app.auto_arrange as i32));
    if h.app.dlg == D_RUN { v.push(format!("  run text=\"{}\"", h.app.dlg_text)); }
    v
}

fn replay_pm(h: &mut Pm, script_text: &str) -> Vec<Vec<String>> {
    let mut states = Vec::new();
    for t in script::parse(script_text) {
        if t == Tok::State { states.push(pm_state(h)); } else { h.feed(&t); }
    }
    states
}

#[test]
fn menus_match_the_c_golden_file() {
    let mut h = pm_with(None);
    let got = replay_pm(&mut h, &case("gui_menu.in"));
    let want = script::state_blocks(&case("gui_menu.expected"));
    // the last <state> comes after "Exit Nova... OK": the C session is over and prints nothing
    assert_eq!(got.len(), want.len() + 1);
    assert!(h.app.done());
    for (i, (g, w)) in got.iter().zip(&want).enumerate() { assert_eq!(g, w, "state block {} of gui_menu", i); }
}

#[test]
fn progman_ini_matches_the_c_golden_file_and_runs_the_extra_items() {
    let ini = case("gui_progman.ini");
    let mut h = pm_with(Some(&ini));
    let got = replay_pm(&mut h, &case("gui_ini.in"));
    let want = script::state_blocks(&case("gui_ini.expected"));
    assert_eq!(got, want);
    // the console commands the C harness printed as [dos_exec ...], in order
    let expect: Vec<String> = case("gui_ini.expected").lines().filter_map(|l| l.strip_prefix("[dos_exec ").map(|r| r.trim_end_matches(']').to_string())).collect();
    assert_eq!(h.gui.console, expect);
}

#[test]
fn look_scenario_runs_and_launches_calc_and_clock() {
    let mut h = pm_with(None);
    replay_pm(&mut h, &case("gui_look.in"));
    assert_eq!(h.gui.launched, vec![("/apps/calc".to_string(), "calc".to_string(), 1), ("/apps/clock".to_string(), "clock".to_string(), 1)]);
    assert_eq!(h.app.dlg, D_NONE);
}

#[test]
fn default_groups_and_icons() {
    let h = pm_with(None);
    let names: Vec<String> = h.app.groups().map(|g| g.title.clone()).collect();
    assert_eq!(names, ["Accessories", "Games", "Applications", "Main"]);       // z-order: Main in front
    let acc = h.app.group("accessories").unwrap();
    let caps: Vec<(&str, &str, i32)> = acc.items.iter().map(|i| (i.cap.as_str(), i.cmd.as_str(), i.icon)).collect();
    assert_eq!(caps, [("Clock", "@clock", ic::CLOCK), ("Calculator", "@calc", ic::CALC), ("DOS Box", "command", ic::PROMPT),
                      ("Log Console", "@logwin", ic::NOTEPAD), ("Log (text)", "logview", ic::PROGRAM)]);
    let main = h.app.group("Main").unwrap();
    assert_eq!(main.items.iter().map(|i| i.icon).collect::<Vec<_>>(), [ic::FILES, ic::PROMPT, ic::NOTEPAD, ic::PROGRAM]);
    let games = h.app.group("Games").unwrap();
    assert_eq!(games.items.iter().map(|i| i.icon).collect::<Vec<_>>(), [ic::DOOM, ic::C, ic::C, ic::MINE]);
}

#[test]
fn ini_parsing_rules() {
    use nova_clients::ini::{parse, Entry};
    let e = parse("; comment\n[ Tools ]\r\n  Notes = edit notes.txt \nbroken line\n=nocaption\nempty=\n[Games]\nTetris=apps/tetris\n");
    assert_eq!(e, vec![
        Entry::Group(" Tools ".into()),
        Entry::Item { caption: "Notes".into(), command: "edit notes.txt".into() },
        Entry::Group("Games".into()),
        Entry::Item { caption: "Tetris".into(), command: "apps/tetris".into() },
    ]);
    // items before any group are ignored, a repeated group name (any case) extends the existing group, groups cap at 16 items
    let mut text = String::from("Orphan=nc\n[main]\nExtra=mem\n[Big]\n");
    for i in 0..20 { text.push_str(&format!("Item{}=cmd{}\n", i, i)); }
    let h = pm_with(Some(&text));
    assert_eq!(h.app.group("Main").unwrap().items.len(), 5);
    assert_eq!(h.app.group("Main").unwrap().items[4].cap, "Extra");
    assert_eq!(h.app.group("Big").unwrap().items.len(), 16);
    assert!(h.app.groups().all(|g| g.items.iter().all(|i| i.cap != "Orphan")));
}

#[test]
fn at_names_launch_clients_and_everything_else_runs_on_the_console() {
    let mut h = pm_with(None);
    h.click(0, 0);                                    // nothing there; focus stays
    h.gui.launch_result = 0;
    h.text("");                                       // no-op
    // Accessories (front: Tab), Clock then Calculator by Enter
    h.key('\t'); h.key('\r');
    h.scan(3); h.key('\r');
    assert_eq!(h.gui.launched[0], ("/apps/clock".to_string(), "clock".to_string(), 1));
    assert_eq!(h.gui.launched[1], ("/apps/calc".to_string(), "calc".to_string(), 1));
    assert!(h.gui.console.is_empty());
}

#[test]
fn run_dialog_accepts_names_with_and_without_at_and_the_calculator_alias() {
    let mut h = pm_with(None);
    for cmd in ["@terminal", "clock", "calculator", "@Calc", "@logwin"] {
        h.scan(20); h.scan(2); h.key('\r');           // File > Run...
        assert_eq!(h.app.dlg, D_RUN);
        h.text(cmd); h.key('\r');
    }
    let paths: Vec<&str> = h.gui.launched.iter().map(|l| l.0.as_str()).collect();
    assert_eq!(paths, ["/apps/terminal", "/apps/clock", "/apps/calc", "/apps/Calc", "/apps/logwin"]);
    assert!(h.gui.launched.iter().all(|l| l.2 == 1 && l.1 == l.0.trim_start_matches("/apps/")));
}

#[test]
fn launch_aliases_from_the_ini_select_the_rust_programs() {
    let mut h = pm_with(Some("[Launch]\nclock=rclock\nCalc=rcalc\nterminal = rterminal\n"));
    assert_eq!(h.app.aliases.get("clock").map(|s| s.as_str()), Some("rclock"));
    for cmd in ["@clock", "@calc", "calculator", "@terminal", "@logwin"] {
        h.scan(20); h.scan(2); h.key('\r'); h.text(cmd); h.key('\r');
    }
    let paths: Vec<&str> = h.gui.launched.iter().map(|l| l.0.as_str()).collect();
    assert_eq!(paths, ["/apps/rclock", "/apps/rcalc", "/apps/rcalc", "/apps/rterminal", "/apps/logwin"]);
    assert_eq!(h.app.groups().count(), 4, "[Launch] is not a visible group");
}

#[test]
fn failed_launch_falls_back_to_the_console_and_games_use_the_bang_prefix() {
    let mut h = pm_with(None);
    h.gui.launch_result = -2;
    h.scan(20); h.scan(2); h.key('\r'); h.text("@clock"); h.key('\r');
    assert_eq!(h.gui.console, ["/apps/clock"]);
    for cmd in ["apps/doom", "apps/winmine", "realms.efi", "apps/Realms extra", "nc", "run primes.c", "domino"] {
        h.scan(20); h.scan(2); h.key('\r'); h.text(cmd); h.key('\r');
    }
    assert_eq!(&h.gui.console[1..], ["!apps/doom", "!apps/winmine", "!realms.efi", "!apps/Realms extra", "nc", "run primes.c", "domino"]);
}

#[test]
fn mouse_double_click_runs_an_item_and_slow_or_distant_clicks_do_not() {
    let mut h = pm_with(None);
    // Main: File Manager at 42,79
    h.click(42, 79); assert!(h.gui.console.is_empty());
    h.gui.now += 600; h.click(42, 79); assert!(h.gui.console.is_empty());
    h.gui.now += 100; h.click(43, 80); assert_eq!(h.gui.console, ["nc"]);
    h.gui.now += 1000; h.click(42, 79); h.click(52, 79); assert_eq!(h.gui.console.len(), 1);
}

#[test]
fn window_buttons_minimise_and_restore_with_the_mouse() {
    let mut h = pm_with(None);
    // maximise by double click on the title bar of Main (0,36 320x182), again to restore
    h.click(160, 46); h.click(160, 46);
    let m = h.app.group("Main").unwrap();
    assert!(m.max && (m.x, m.y, m.w, m.h) == (0, 36, 640, 364));
    h.gui.now += 1000;
    h.click(320, 46); h.click(320, 46);
    let m = h.app.group("Main").unwrap();
    assert!(!m.max && (m.x, m.y, m.w, m.h) == (0, 36, 320, 182));
    // the minimise gadget iconises it; Window > Tile makes room at the bottom, a double click on the icon restores it
    h.gui.now += 1000;
    h.click(4 + 312 - 36 + 8, 40 + 8);
    assert!(h.app.group("Main").unwrap().min);
    h.scan(20); h.scan(3); h.scan(3); h.key('t');
    h.gui.now += 1000;
    h.click(38, 372); h.click(38, 372);
    assert!(!h.app.group("Main").unwrap().min);
}

#[test]
fn dragging_a_group_title_moves_it_inside_the_screen() {
    let mut h = pm_with(None);
    for t in script::parse("<drag 160,46,400,300>") { h.feed(&t); }
    let m = h.app.group("Main").unwrap();
    assert_eq!((m.x, m.y), (240, 218));
    for t in script::parse("<drag 400,226,900,900>") { h.feed(&t); }
    let m = h.app.group("Main").unwrap();
    assert_eq!((m.x, m.y), (640 - m.w, 400 - m.h));
}

#[test]
fn exit_dialog_ends_the_session_and_cancel_keeps_it() {
    let mut h = pm_with(None);
    h.scan(20); h.key('x'); assert_eq!(h.app.dlg, D_EXIT);
    h.scan(0x17); assert_eq!(h.app.dlg, D_NONE); assert!(!h.app.done());
    h.scan(20); h.key('x'); h.key('\r');
    assert!(h.app.done());
    h.scan(20); h.key('h'); h.key('a'); assert_eq!(h.app.dlg, D_ABOUT);
}

#[test]
fn losing_focus_dims_the_title_bar_and_the_loop_runs_to_the_exit_dialog() {
    let mut gui = FakeGui::new();
    let mut app = ProgMan::open(&mut gui, FakeHost::new()).unwrap();
    let w = app.win();
    gui.push(w, Event::Focus(false));
    gui.scan(w, 20); gui.key(w, 'x'); gui.key(w, '\r');
    run(&mut gui, &mut app);
    assert!(app.done());
    assert!(gui.wins.is_empty(), "the desktop window is destroyed on exit");
    assert!(app.state_line().starts_with("active=-"));
}

// ---------------------------------------------------------------- Terminal
#[test]
fn terminal_replays_the_c_session_and_its_golden_text() {
    let mut h = H::new(|g| Terminal::open(g, FakeHost::new()).unwrap());
    let mut got: Vec<String> = Vec::new();
    for t in script::parse(&case("gui_term.in")) {
        match t {
            Tok::Text => got.extend(h.app.dump().lines().map(|l| l.to_string())),
            Tok::Mouse(..) => {}                                      // the C test resizes the window with a drag: tested separately below
            t => h.feed(&t),
        }
    }
    assert_eq!(got, script::text_lines(&case("gui_term.expected")));
    assert_eq!(h.gui.console, ["nc"]);
    assert!(h.app.done(), "exit closes the window");
    assert_eq!(h.app.host.chdirs, ["/"], "the shell directory follows the terminal's before a console program");
}

#[test]
fn terminal_resize_changes_the_grid() {
    let mut h = H::new(|g| Terminal::open(g, FakeHost::new()).unwrap());
    assert_eq!(h.app.grid(), (76, 23));
    let w = h.win();
    h.gui.user_resize(w, 600, 300); h.pump();
    assert_eq!(h.app.grid(), (100, 30));
    h.gui.user_resize(w, 1200, 500); h.pump();
    assert_eq!(h.app.grid(), (106, 50), "at most 106 columns");
    h.gui.user_resize(w, 20, 10); h.pump();
    assert_eq!(h.app.grid(), (10, 3), "at least 10 x 3");
}

#[test]
fn terminal_commands_history_and_editing() {
    let mut h = H::new(|g| Terminal::open(g, FakeHost::new()).unwrap());
    h.text("echo one\r"); h.text("echo two\r"); h.text("echo two\r");        // a repeated line is stored once
    h.scan(1); assert_eq!(h.app.input().0, "echo two");
    h.scan(1); assert_eq!(h.app.input().0, "echo one");
    h.scan(1); assert_eq!(h.app.input().0, "echo one", "already at the oldest");
    h.scan(2); h.scan(2); assert_eq!(h.app.input().0, "");
    h.text("echo ab"); h.scan(4); h.text("X"); assert_eq!(h.app.input(), ("echo aXb", 7));
    h.scan(5); assert_eq!(h.app.input().1, 0); h.scan(8); assert_eq!(h.app.input().0, "cho aXb");
    h.scan(6); assert_eq!(h.app.input().1, 7);
    h.scan(0x17); assert_eq!(h.app.input().0, "");
    // 32 entries of history only
    for i in 0..40 { h.text(&format!("echo {}\r", i)); }
    for _ in 0..40 { h.scan(1); }
    assert_eq!(h.app.input().0, "echo 8");
    assert_eq!(h.app.host.commands.last().unwrap(), &("echo 39".to_string(), "/".to_string()));
}

#[test]
fn terminal_cd_dir_cls_and_unknown_commands() {
    let mut h = H::new(|g| Terminal::open(g, FakeHost::new()).unwrap());
    h.text("cd docs\r"); assert_eq!(h.app.cwd(), "/docs");
    h.text("dir\r"); assert!(h.app.dump().contains("| Directory of /docs"));
    h.text("CD ..\r"); assert_eq!(h.app.cwd(), "/");
    h.text("cd /apps/\r"); assert_eq!(h.app.cwd(), "/apps");
    h.text("cd nowhere\r"); assert!(h.app.dump().contains("The system cannot find the path specified."));
    assert_eq!(h.app.cwd(), "/apps");
    h.text("cdx\r"); assert!(h.app.dump().contains("Bad command or file name"));
    h.text("cls\r"); assert_eq!(h.app.dump(), "|nova:/apps> \n");
    h.text("  echo  spaced  \r"); assert!(h.app.dump().contains("| spaced"));
    h.text("   \r"); // blank lines only echo the prompt
}

#[test]
fn terminal_console_programs_get_the_cwd_and_scrollback_is_bounded() {
    let mut h = H::new(|g| Terminal::open(g, FakeHost::new()).unwrap());
    h.text("cd apps\r");
    for p in ["edit x.txt", "NANO", "nc", "ed", "command", "doom", "apps/winmine", "Realms"] { h.text(&format!("{}\r", p)); }
    assert_eq!(h.gui.console, ["edit x.txt", "NANO", "nc", "ed", "command", "doom", "apps/winmine", "Realms"].map(String::from));
    assert!(h.app.host.chdirs.iter().all(|d| d == "/apps"));
    assert!(h.app.host.commands.iter().all(|(c, _)| !c.starts_with("edit")), "never sent to run_command");
    for _ in 0..30 { h.text("long\r"); }                              // 1200+ lines: the ring holds 400
    h.scan(9); h.scan(9); h.scan(9);
    assert_eq!(h.app.scroll(), 66, "three pages of 22 lines");
    for _ in 0..40 { h.scan(9); }
    assert!(h.app.scroll() <= 401);
    h.text("x"); assert_eq!(h.app.scroll(), 0, "typing returns to the bottom");
}

#[test]
fn terminal_wraps_tabs_and_shows_the_input_tail() {
    let mut h = H::new(|g| Terminal::open(g, FakeHost::new()).unwrap());
    h.text("wide\r");
    let d = h.app.dump();
    assert!(d.contains(&format!("|{}\n", "0123456789".repeat(7) + "012345")));        // 76 columns
    let long = "a".repeat(100);
    h.text(&long);
    // the line editor keeps the cursor visible: painting does not panic and the cursor cell is drawn gray
    assert_eq!(h.app.input().1, 100);
    let b = &h.gui.first().buf;
    assert!(b.data().iter().any(|&p| p == nova_gui::C_GRAY));
}

#[test]
fn terminal_without_services_says_so_and_close_ends_the_loop() {
    // a Host that has no services protocol
    struct NoSvc;
    impl nova_gui::Host for NoSvc {
        fn cwd(&mut self) -> String { "/".into() }
        fn is_dir(&mut self, _p: &str) -> bool { true }
        fn shell_chdir(&mut self, _p: &str) {}
        fn run_command(&mut self, _l: &str, _c: &str) -> Option<(i32, Vec<u8>)> { None }
        fn read_file(&mut self, _p: &str, _m: usize) -> Option<Vec<u8>> { None }
    }
    let mut gui = FakeGui::new();
    let mut t = Terminal::open(&mut gui, NoSvc).unwrap();
    let w = t.win();
    gui.type_text(w, "ver\r");
    gui.push(w, Event::Close);
    run(&mut gui, &mut t);
    assert!(t.dump().contains("terminal: no services protocol"));
    assert!(t.done());
}

// ---------------------------------------------------------------- Calculator
fn btn(label: &str) -> (i32, i32) {
    const L: [[&str; 6]; 4] = [["MC", "7", "8", "9", "/", "sqrt"], ["MR", "4", "5", "6", "*", "%"], ["MS", "1", "2", "3", "-", "1/x"], ["M+", "0", "+/-", ".", "+", "="]];
    for (r, row) in L.iter().enumerate() { for (c, l) in row.iter().enumerate() { if *l == label { return (6 + c as i32 * 34 + 15, 64 + r as i32 * 26 + 11); } } }
    match label { "Back" => (6 + 32, 50), "CE" => (6 + 68 + 32, 50), "C" => (6 + 136 + 32, 50), _ => panic!("no button {}", label) }
}

type Cx = H<Calc>;
fn calc() -> Cx { H::new(|g| Calc::open(g).unwrap()) }
fn clicks(h: &mut Cx, labels: &[&str]) { for l in labels { let (x, y) = btn(l); h.click(x, y); } }
fn typed(h: &mut Cx, s: &str) { h.scan(0x17); h.text(s); }

#[test]
fn calculator_window_and_mouse_arithmetic() {
    let mut h = calc();
    let w = h.gui.first();
    assert_eq!((w.title.as_str(), w.buf.width(), w.buf.height(), w.x, w.y, w.icon), ("Calculator", 212, 168, 200, 80, ic::CALC));
    clicks(&mut h, &["1", "2", "+", "3", "0", "="]);
    assert_eq!(h.app.display(), "42");
    assert!(h.gui.first().presents >= 2);
}

use nova_gui::surface::Surface as _;

#[test]
fn calculator_keyboard_cases_of_the_c_test() {
    let mut h = calc();
    for (keys, shown) in [("7*6\r", "42"), ("100/8=", "12.5"), ("144q", "12"), ("5/0=", "Error"), ("0.1+0.2=", "0.3"), ("9n+4=", "-5"),
                          ("123\u{8}", "12"), ("2+3*4=", "20"), ("1,5+1=", "2.5"), ("2r", "0.5"), ("50+10%", "5"), ("1/3=", "0.33333333"),
                          ("999999999999+1=", "Error"), ("12345678901234", "123456789012"), ("0.5=", "0.5")] {
        typed(&mut h, keys);
        assert_eq!(h.app.display(), shown, "after {:?}", keys);
    }
}

#[test]
fn calculator_error_state_locks_everything_but_c_and_ce() {
    let mut h = calc();
    typed(&mut h, "5/0=");
    assert_eq!(h.app.display(), "Error");
    h.text("123+");
    assert_eq!(h.app.display(), "Error");
    h.scan(8); assert_eq!(h.app.display(), "0");                        // Del = CE clears the error
    typed(&mut h, "4nq");
    assert_eq!(h.app.display(), "Error", "square root of a negative number");
}

#[test]
fn calculator_memory_with_the_mouse() {
    let mut h = calc();
    typed(&mut h, "25");
    clicks(&mut h, &["MS"]); assert_eq!(h.app.memory(), 25.0);
    h.scan(0x17); assert_eq!(h.app.display(), "0");
    clicks(&mut h, &["MR"]); assert_eq!(h.app.display(), "25");
    clicks(&mut h, &["M+"]); assert_eq!(h.app.memory(), 50.0);
    clicks(&mut h, &["MC"]); assert_eq!(h.app.memory(), 0.0);
    // the "M" marker is drawn while the memory holds a value
    clicks(&mut h, &["MS"]);
    assert_eq!(h.app.memory(), 25.0);
}

#[test]
fn calculator_button_released_elsewhere_does_nothing_and_back_ce_c_work() {
    let mut h = calc();
    let (x, y) = btn("9");
    h.mv(x, y, 0); h.press(x, y);
    let down_hash = h.hash();
    h.mv(100, 160, 1); h.release(100, 160);
    assert_eq!(h.app.display(), "0");
    assert_ne!(down_hash, h.hash(), "the pressed look goes away");
    clicks(&mut h, &["1", "2", "3", "Back"]); assert_eq!(h.app.display(), "12");
    clicks(&mut h, &["CE"]); assert_eq!(h.app.display(), "0");
    clicks(&mut h, &["7", "+", "C"]); assert_eq!(h.app.display(), "0");
    clicks(&mut h, &["5", "+/-"]); assert_eq!(h.app.display(), "-5");
    clicks(&mut h, &["+/-"]); assert_eq!(h.app.display(), "5");
    clicks(&mut h, &["sqrt"]); assert!(h.app.display().starts_with("2.2360679"));
    clicks(&mut h, &["C", "4", "1/x"]); assert_eq!(h.app.display(), "0.25");
}

#[test]
fn calculator_run_loop_ends_on_close() {
    let mut gui = FakeGui::new();
    let mut c = Calc::open(&mut gui).unwrap();
    let w = c.win();
    gui.type_text(w, "6*7=");
    gui.push(w, Event::Close);
    run(&mut gui, &mut c);
    assert_eq!(c.display(), "42");
    assert!(gui.wins.is_empty());
}

// ---------------------------------------------------------------- Clock
#[test]
fn clock_window_follows_the_rtc() {
    let mut h = H::new(|g| { g.clock.hour = 3; g.clock.min = 0; g.clock.sec = 0; Clock::open(g).unwrap() });
    let w = h.gui.first();
    assert_eq!((w.title.as_str(), w.buf.width(), w.buf.height(), w.x, w.y, w.icon), ("Clock", 164, 162, 420, 60, ic::CLOCK));
    assert_eq!(h.app.time_text(), "03:00:00");
    assert_eq!(w.buf.get(82 + 30, 64), C_BLACK, "the hour hand points right at 3 o'clock");
    let (p, hash) = (w.presents, h.hash());
    h.gui.now += 200; h.pump();
    assert_eq!((h.gui.first().presents, h.hash()), (p, hash), "no redraw while the time is the same");
    for (hh, mm, ss) in [(9, 45, 15), (12, 30, 45)] {
        h.gui.clock.hour = hh; h.gui.clock.min = mm; h.gui.clock.sec = ss;
        h.gui.now += 200; h.pump();
        assert_eq!(h.app.time_text(), format!("{:02}:{:02}:{:02}", hh, mm, ss));
        assert_ne!(h.hash(), hash);
    }
    assert!(h.gui.first().presents >= p + 2);
}

#[test]
fn clock_closes_on_esc_and_on_the_close_gadget_and_redraws_on_focus() {
    for ev in [Event::Key { scan: 0x17, ch: 0 }, Event::Close] {
        let mut gui = FakeGui::new();
        let mut c = Clock::open(&mut gui).unwrap();
        let w = c.win();
        gui.push(w, ev);
        run(&mut gui, &mut c);
        assert!(c.done() && gui.wins.is_empty());
    }
    let mut h = H::new(|g| Clock::open(g).unwrap());
    let p = h.gui.first().presents;
    let w = h.win();
    h.gui.push(w, Event::Focus(true)); h.pump();
    assert_eq!(h.gui.first().presents, p + 1);
}

#[test]
fn clients_report_a_missing_desktop_session() {
    let mut gui = FakeGui::new();
    gui.no_desktop = true;
    assert!(Clock::open(&mut gui).is_err());
    assert!(Calc::open(&mut gui).is_err());
    assert!(Terminal::open(&mut gui, FakeHost::new()).is_err());
    assert!(ProgMan::open(&mut gui, FakeHost::new()).is_err());
    assert!(LogWin::open(&mut gui, FakeLog::new()).is_err());
    assert_eq!(nova_clients::no_desktop("rclock"), "rclock: no desktop session (start it with `gui`)");
}

// ---------------------------------------------------------------- Log Console
fn log_win() -> H<LogWin<FakeLog>> {
    let mut l = FakeLog::new();
    for i in 0..60u32 { l.add(1000 * i, (i % 10) as u8, (i % 6) as u8, &format!("message {}", i)); }
    H::new(|g| LogWin::open(g, l).ok().unwrap())
}

#[test]
fn log_console_filters_by_level_and_facility() {
    let mut h = log_win();
    assert_eq!(h.app.state(), "level=verbose facility=all follow=1 shown=60 total=60 top=31");
    h.key('3'); assert_eq!(h.app.state(), "level=warning facility=all follow=1 shown=30 total=60 top=1");
    h.key('6');
    h.click(174, 10);                                  // Facility: next
    assert_eq!(h.app.state(), "level=verbose facility=kernel follow=1 shown=6 total=60 top=0");
    h.rclick(174, 10); h.rclick(174, 10);              // previous twice: all, then app
    assert_eq!(h.app.state(), "level=verbose facility=app follow=1 shown=6 total=60 top=0");
    h.key('f'); assert!(h.app.state().contains("facility=all"));
    h.key('F'); assert!(h.app.state().contains("facility=app"));
    h.rclick(54, 10); assert!(h.app.state().starts_with("level=debug"), "right click = previous level");
    h.click(54, 10); h.click(54, 10);
    assert!(h.app.state().starts_with("level=critical"), "wraps around: verbose, critical");
}

#[test]
fn log_console_scrolling_follow_and_scroll_bar() {
    let mut h = log_win();
    // rows = (300 - 22 - 12 - 4) / 9 = 29
    h.scan(5); assert_eq!(h.app.state(), "level=verbose facility=all follow=0 shown=60 total=60 top=0");
    h.scan(10); assert!(h.app.state().ends_with("top=28"));
    h.scan(2); assert!(h.app.state().ends_with("top=29"));
    h.scan(1); h.scan(1); assert!(h.app.state().ends_with("top=27"));
    h.scan(6); assert!(h.app.state().contains("follow=1") && h.app.state().ends_with("top=31"));
    h.key(' '); assert!(h.app.state().contains("follow=0"));
    h.click(300, 10); assert!(h.app.state().contains("follow=1"), "the Follow check box toggles");
    h.scan(5); h.click(548, 250);
    assert!(h.app.state().ends_with("top=28"), "below the thumb pages down");
    h.click(548, 285);
    assert!(h.app.state().ends_with("top=31"), "clamped at the end");
    h.click(548, 30);
    assert!(h.app.state().ends_with("top=3"), "above the thumb pages up");
}

#[test]
fn log_console_follows_new_entries_clears_and_closes() {
    let mut h = log_win();
    h.app.src.add(70_000, 0, 1, "late entry");
    h.gui.now += 200; h.pump();
    assert_eq!(h.app.state(), "level=verbose facility=all follow=1 shown=61 total=61 top=32");
    h.key('c'); assert!(h.app.state().contains("shown=0 total=0 top=0"));
    assert_eq!(h.app.src.cleared, 1);
    h.app.src.add(80_000, 1, 3, "after clear");
    h.gui.now += 200; h.pump();
    assert!(h.app.state().contains("shown=1 total=1"));
    h.click(340, 10); assert_eq!(h.app.src.cleared, 2, "the Clear button too");
    let w = h.win();
    h.gui.push(w, Event::Key { scan: 0x17, ch: 0 });
    h.pump();
    assert!(h.app.done());
}

#[test]
fn log_console_model_line_format_and_lost_entries() {
    use nova_clients::logmodel::{level_letter, level_name, LogModel};
    let mut l = FakeLog::new();
    l.add(12_345, 1, 3, "volume loaded");
    let m = LogModel::new(&mut l);
    assert_eq!(m.line(&m.entries[0]), "[   12.345] I disk     volume loaded");
    assert_eq!((level_name(0), level_letter(5), level_name(9), level_letter(-1)), ("critical", 'V', "?", '?'));
    // entries the kernel dropped before we asked show up as `lost`
    let mut l = FakeLog::new();
    for i in 0..10 { l.add(i, 0, 3, "x"); }
    let mut m = LogModel::new(&mut l);
    for i in 0..5 { l.add(100 + i, 0, 3, "y"); }       // seq 10..14
    l.records.retain(|r| r.seq < 10 || r.seq >= 12);   // 10 and 11 vanish before the next poll
    assert_eq!(m.poll(&mut l), 3);
    assert_eq!(m.lost, 2);
    let none = LogWin::<FakeLog>::open(&mut FakeGui::new(), { let mut x = FakeLog::new(); x.present = false; x });
    assert_eq!(none.err(), Some("logwin: this kernel has no log service"));
}
