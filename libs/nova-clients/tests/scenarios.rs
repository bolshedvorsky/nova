//! The C GUI scenarios (tests/cases/gui_*.in) replayed against the Rust clients on the fake GUI service, plus keyboard and
//! mouse sessions for every client. The golden files of the C tests are the oracle wherever the scenario involves only the client.
mod common;
use common::script::{self, Tok};
use common::*;
use nova_clients::calc::Calc;
use nova_clients::clock::Clock;
use nova_clients::logwin::LogWin;
use nova_clients::terminal::Terminal;
use nova_clients::{run, Client};
use nova_gui::fake::{FakeGui, FakeHost, FakeLog};
use nova_gui::{ic, Event};

fn case(name: &str) -> String {
    std::fs::read_to_string(format!("{}/../../tests/cases/{}", env!("CARGO_MANIFEST_DIR"), name)).unwrap()
}

// ---------------------------------------------------------------- Terminal
#[test]
fn terminal_replays_the_c_session_and_its_golden_text() {
    let mut h = H::new(|g| Terminal::open(g, FakeHost::new()).unwrap());
    let w = h.win();
    h.gui.user_resize(w, 640, 336); h.pump();                         // the golden was made on a 640x400 desktop: 80x21
    let mut got: Vec<String> = Vec::new();
    for t in script::parse(&case("gui_term.in")) {
        match t {
            Tok::Text => got.extend(h.app.dump().lines().map(|l| l.to_string())),
            Tok::Mouse(..) => {}                                      // the C test resizes the window with a drag: tested separately below
            t => h.feed(&t),
        }
    }
    assert_eq!(got, script::text_lines(&case("gui_term.expected")));
    assert!(h.gui.console.is_empty(), "nc runs inside the terminal window: no console round trip");
    assert!(h.gui.launched.is_empty());
    assert_eq!(h.app.host.envs, [("NOVA_WINDOW".to_string(), Some("1".to_string())), ("NOVA_WINDOW".to_string(), None)], "the window is handed over and taken back");
    assert!(h.app.done(), "exit closes the window");
    assert_eq!(h.app.host.chdirs, ["/"], "the shell directory follows the terminal's before a console program");
}

#[test]
fn terminal_resize_changes_the_grid() {
    let mut h = H::new(|g| Terminal::open(g, FakeHost::new()).unwrap());
    assert_eq!(h.app.grid(), (80, 24));
    let w = h.win();
    h.gui.user_resize(w, 800, 480); h.pump();
    assert_eq!(h.app.grid(), (100, 30));
    h.gui.user_resize(w, 1200, 500); h.pump();
    assert_eq!(h.app.grid(), (106, 31), "at most 106 columns");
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
fn terminal_paste_and_context_menu_use_the_system_clipboard() {
    let mut h = H::new(|g| Terminal::open(g, FakeHost::new()).unwrap());
    h.gui.clipboard = "echo a\nb".into();
    h.key('\u{16}');                                           // Ctrl-V: line breaks become spaces
    assert_eq!(h.app.input().0, "echo a b");
    h.scan(0x17);
    h.text("echo hi\r");
    h.rclick(20, 20);                                          // the menu: Paste (row 0), Copy All (row 1), separator, Clear
    let m = h.app.menu_rect().expect("right click opens the menu");
    h.click(m.x + 20, m.y + 4 + 22 + 11);                      // Copy All
    assert!(h.app.menu_rect().is_none());
    assert!(h.gui.clipboard.contains("echo hi"), "the scrollback is on the clipboard: {:?}", h.gui.clipboard);
    h.rclick(20, 20);
    let m = h.app.menu_rect().unwrap();
    h.click(m.x + 20, m.y + 4 + 11);                           // Paste
    assert!(h.app.input().0.contains("echo hi"));
    h.rclick(20, 20);
    h.scan(0x17);                                              // Esc closes it without touching the input
    assert!(h.app.menu_rect().is_none());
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
    for p in ["edit x.txt", "NANO", "nc", "ed", "command", "doom", "diablo", "apps/winmine", "Realms", "logview"] { h.text(&format!("{}\r", p)); }
    assert_eq!(h.gui.console, ["ed", "command", "doom", "diablo", "Realms"].map(String::from), "full-screen programs still use the console");
    assert_eq!(h.gui.launched.len(), 1, "only the windowed Minesweeper starts as a task; text programs typed at the prompt run in the terminal's window");
    assert!(h.gui.launched[0].0.ends_with("winmine"), "{:?}", h.gui.launched);
    let ran: Vec<&str> = h.app.host.commands.iter().map(|c| c.0.as_str()).filter(|c| ["edit x.txt", "NANO", "nc", "logview"].contains(c)).collect();
    assert_eq!(ran, ["edit x.txt", "NANO", "nc", "logview"]);
    assert!(h.app.host.chdirs.iter().all(|d| d == "/apps"));
    for _ in 0..30 { h.text("long\r"); }                              // 1200+ lines: the ring holds 400
    h.scan(9); h.scan(9); h.scan(9);
    assert_eq!(h.app.scroll(), 69, "three pages of 23 lines");
    for _ in 0..40 { h.scan(9); }
    assert!(h.app.scroll() <= 401);
    h.text("x"); assert_eq!(h.app.scroll(), 0, "typing returns to the bottom");
}

#[test]
fn terminal_wraps_tabs_and_shows_the_input_tail() {
    let mut h = H::new(|g| Terminal::open(g, FakeHost::new()).unwrap());
    h.text("wide\r");
    let d = h.app.dump();
    assert!(d.contains(&format!("|{}\n", "0123456789".repeat(8))));                     // 80 columns
    let long = "a".repeat(100);
    h.text(&long);
    // the line editor keeps the cursor visible: painting does not panic and the cursor cell is drawn gray
    assert_eq!(h.app.input().1, 100);
    let b = &h.gui.first().buf;
    assert!(b.data().iter().any(|&p| p == 0xC0C0C0));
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
    assert_eq!(w.buf.get(82 + 30, 64), nova_gui::ui::pal::TEXT, "the hour hand points right at 3 o'clock");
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


// ---------------------------------------------------------------- Log Console
fn log_win() -> H<LogWin<FakeLog>> {
    let mut l = FakeLog::new();
    for i in 0..60u32 { l.add(1000 * i, (i % 10) as u8, (i % 6) as u8, &format!("message {}", i)); }
    H::new(|g| LogWin::open(g, l).ok().unwrap())
}

#[test]
fn log_console_filters_by_level_and_facility() {
    let mut h = log_win();
    assert_eq!(h.app.state(), "level=verbose facility=all follow=1 shown=60 total=60 top=44");
    h.key('3'); assert_eq!(h.app.state(), "level=warning facility=all follow=1 shown=30 total=60 top=14");
    h.key('6');
    h.click(200, 10);                                  // Facility: next
    assert_eq!(h.app.state(), "level=verbose facility=kernel follow=1 shown=6 total=60 top=0");
    h.rclick(200, 10); h.rclick(200, 10);              // previous twice: all, then app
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
    // rows = (300 - 22 - 18 - 4) / 16 = 16, a page is 15
    h.scan(5); assert_eq!(h.app.state(), "level=verbose facility=all follow=0 shown=60 total=60 top=0");
    h.scan(10); assert!(h.app.state().ends_with("top=15"));
    h.scan(2); assert!(h.app.state().ends_with("top=16"));
    h.scan(1); h.scan(1); assert!(h.app.state().ends_with("top=14"));
    h.scan(6); assert!(h.app.state().contains("follow=1") && h.app.state().ends_with("top=44"));
    h.key(' '); assert!(h.app.state().contains("follow=0"));
    h.click(300, 10); assert!(h.app.state().contains("follow=1"), "the Follow check box toggles");
    h.scan(5); h.click(548, 250);
    assert!(h.app.state().ends_with("top=15"), "below the thumb pages down");
    h.click(548, 275); h.click(548, 275);
    assert!(h.app.state().ends_with("top=44"), "clamped at the end");
    h.click(548, 30);
    assert!(h.app.state().ends_with("top=29"), "above the thumb pages up");
}

#[test]
fn log_console_follows_new_entries_clears_and_closes() {
    let mut h = log_win();
    h.app.src.add(70_000, 0, 1, "late entry");
    h.gui.now += 200; h.pump();
    assert_eq!(h.app.state(), "level=verbose facility=all follow=1 shown=61 total=61 top=45");
    h.key('c'); assert!(h.app.state().contains("shown=0 total=0 top=0"));
    assert_eq!(h.app.src.cleared, 1);
    h.app.src.add(80_000, 1, 3, "after clear");
    h.gui.now += 200; h.pump();
    assert!(h.app.state().contains("shown=1 total=1"));
    h.click(400, 10); assert_eq!(h.app.src.cleared, 2, "the Clear button too");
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

// ---------------------------------------------------------------- Activity Monitor
mod activity {
    use super::*;
    use nova_clients::activity::{bytes, percent, rate, Monitor, Tab};
    use nova_gui::api::{GuiProc, GuiSys, PROC_KERNEL};
    use nova_gui::Gui;

    fn proc(id: u32, name: &str, cpu_ms: u32, dr: u64, dw: u64) -> GuiProc {
        let mut p = GuiProc::EMPTY;
        p.id = id; p.cpu_ms = cpu_ms; p.disk_read = dr; p.disk_write = dw; p.windows = 1; p.mem_kb = 2048 + 1000 * id;
        for (d, b) in p.name.iter_mut().zip(name.bytes()) { *d = b; }
        p
    }
    fn kernel(cpu_ms: u32) -> GuiProc { let mut p = proc(0, "nova (kernel, desktop)", cpu_ms, 0, 0); p.flags = PROC_KERNEL; p.windows = 0; p }

    #[test]
    fn formats() {
        assert_eq!(bytes(512), "512 B");
        assert_eq!(bytes(1536), "1.5 KB");
        assert_eq!(bytes(3 * 1024 * 1024 + 512 * 1024), "3.5 MB");
        assert_eq!(rate(2048), "2.0 KB/s");
        assert_eq!(percent(123), "12.3 %");
    }

    #[test]
    fn rates_come_from_two_samples_and_rows_sort_by_the_active_column() {
        let mut h = H::new(|g| {
            g.procs = vec![kernel(100), proc(1, "files", 50, 0, 0), proc(2, "terminal", 10, 1000, 0)];
            g.sys = Some(GuiSys { uptime_ms: 5000, tasks: 2, windows: 3, heap_kb: 900, heap_peak_kb: 1200, ..GuiSys::default() });
            Monitor::open(g).unwrap()
        });
        assert_eq!(h.app.rows().len(), 3);
        assert!(h.app.rows().iter().all(|r| r.cpu_tenths == 0), "no rates from a single sample");
        // one second later: files used 300 ms of CPU, terminal read 4000 bytes and wrote 2000
        h.gui.now += 1000;
        h.gui.procs = vec![kernel(150), proc(1, "files", 350, 0, 0), proc(2, "terminal", 20, 5000, 2000)];
        h.gui.sys = Some(GuiSys { uptime_ms: 6000, disk_read: 4000, disk_write: 2000, disk_ops: 3, ..h.gui.sys.unwrap() });
        h.app.tick(&mut h.gui);
        let top = &h.app.rows()[0];
        assert_eq!((top.name.as_str(), top.cpu_tenths), ("files", 300), "30.0 % and sorted first by % CPU");
        let term = h.app.rows().iter().find(|r| r.name == "terminal").unwrap();
        assert_eq!((term.read_rate, term.write_rate), (4000, 2000));
        h.app.set_sort(1);
        assert_eq!(h.app.rows().iter().map(|r| r.id).collect::<Vec<_>>(), [0, 1, 2], "the PID column sorts ascending");
        h.app.set_sort(2);
        h.app.set_tab(Tab::Disk);
        assert_eq!(h.app.rows()[0].name, "terminal", "the Disk tab sorts by bytes read");
        let (cpu, disk) = h.app.history();
        assert_eq!(cpu.last().copied(), Some(300 + 50 + 10), "total load: kernel 5 % + files 30 % + terminal 1 %");
        assert_eq!(disk.last().copied(), Some(6000));
    }

    #[test]
    fn paints_every_tab_and_says_the_network_is_down() {
        let mut h = H::new(|g| {
            g.procs = vec![kernel(10), proc(1, "files", 5, 10, 10)];
            g.sys = Some(GuiSys::default());
            Monitor::open(g).unwrap()
        });
        for k in ['2', '3', '4', '1'] {
            h.key(k);
            h.app.draw(&mut h.gui);
            let s = h.gui.surface(h.app.win()).unwrap();
            assert!(s.pixels().iter().any(|&c| c == 0xFFFFFF), "the list is painted");
        }
        h.key('4');
        assert_eq!(h.app.tab(), Tab::Network);
        assert_eq!(h.app.sys().net_present, 0);
        h.key('\u{1b}');
        assert!(h.app.done(), "Esc closes");
    }

    #[test]
    fn network_traffic_shows_per_task_with_rates() {
        let mut h = H::new(|g| {
            g.procs = vec![kernel(10), proc(1, "wget", 5, 0, 0)];
            g.sys = Some(GuiSys { net_present: 1, ..GuiSys::default() });
            Monitor::open(g).unwrap()
        });
        h.gui.now += 1000;
        h.gui.procs[1].net_rx = 8000; h.gui.procs[1].net_tx = 500;
        h.gui.sys = Some(GuiSys { net_present: 1, net_rx: 8000, net_tx: 500, ..GuiSys::default() });
        h.app.tick(&mut h.gui);
        h.app.set_tab(Tab::Network);
        let top = &h.app.rows()[0];
        assert_eq!((top.name.as_str(), top.net_rx, top.rx_rate, top.tx_rate), ("wget", 8000, 8000, 500));
        h.app.draw(&mut h.gui);
    }

    #[test]
    fn without_the_service_calls_the_window_still_opens_empty() {
        let mut h = H::new(|g| Monitor::open(g).unwrap());
        assert!(h.app.rows().is_empty());
        h.app.draw(&mut h.gui);
    }
}
