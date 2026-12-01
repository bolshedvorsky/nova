//! Pixel parity: the Rust clients draw exactly what the C clients draw for the same state (FNV hashes of the window surface,
//! computed by the former C harness from the C clients and gfx.c; committed in tests/reference/c_hashes.txt).
mod common;
use common::*;
use nova_clients::calc::Calc;
use nova_clients::clock::draw_face;
use nova_clients::progman::ProgMan;
use nova_gui::fake::FakeHost;
use nova_gui::{Buffer, WallClock};

fn face(h: i32, m: i32, s: i32) -> u64 {
    let mut b = Buffer::new(164, 162);
    draw_face(&mut b, &WallClock { year: 2026, month: 11, day: 28, hour: h, min: m, sec: s });
    b.hash()
}

#[test]
fn clock_faces_match_c() {
    same_as_c("clock_10_09_30", face(10, 9, 30));
    same_as_c("clock_03_00_00", face(3, 0, 0));
    same_as_c("clock_09_45_15", face(9, 45, 15));
    same_as_c("clock_12_30_45", face(12, 30, 45));
    same_as_c("clock_00_00_00", face(0, 0, 0));
    same_as_c("clock_23_59_59", face(23, 59, 59));
}

fn calc_hash(c: &Calc) -> u64 { let mut b = Buffer::new(212, 168); c.paint(&mut b); b.hash() }
fn keys(c: &mut Calc, s: &str) { for k in s.bytes() { c.key(k); } }

#[test]
fn calculator_matches_c() {
    let mut c = Calc::new(1);
    same_as_c("calc_initial", calc_hash(&c));
    keys(&mut c, "12+30=");
    same_as_c("calc_12_plus_30", calc_hash(&c));
    c.key(b'C'); keys(&mut c, "100/8=");
    same_as_c("calc_100_div_8", calc_hash(&c));
    c.key(b'C'); keys(&mut c, "5/0=");
    same_as_c("calc_error", calc_hash(&c));
    c.key(b'C'); keys(&mut c, "25"); c.key(b'c'); c.key(b'C');
    same_as_c("calc_memory", calc_hash(&c));
    c.key(b'a'); c.key(b'C'); keys(&mut c, "0.1+0.2=");
    same_as_c("calc_decimals", calc_hash(&c));
}

#[test]
fn calculator_pressed_button_matches_c() {
    let mut h = H::new(|g| Calc::open(g).unwrap());
    let w = h.win();
    h.gui.mv(w, 45, 95, 0); h.gui.press(w, 45, 95, 1);
    h.pump();
    same_as_c("calc_pressed_7", h.hash());
}

fn pm() -> H<ProgMan<FakeHost>> { H::new(|g| ProgMan::open(g, FakeHost::new()).unwrap()) }

#[test]
fn program_manager_matches_c() {
    let mut h = pm();
    same_as_c("progman_default", h.hash());
    h.scan(20); same_as_c("progman_menu_file", h.hash());
    h.scan(2); h.scan(2); same_as_c("progman_menu_file_sel3", h.hash());
    h.scan(0x17); h.scan(20); h.scan(3); h.scan(3); same_as_c("progman_menu_window", h.hash());
    h.scan(0x17); h.scan(20); h.scan(2); h.key('\r'); same_as_c("progman_dlg_run", h.hash());
    h.text("run primes.c"); same_as_c("progman_dlg_run_typed", h.hash());
    h.scan(0x17); h.scan(20); h.key('h'); h.key('a'); same_as_c("progman_dlg_about", h.hash());
    h.key('\r'); h.scan(20); h.key('x'); same_as_c("progman_dlg_exit", h.hash());
    h.scan(0x17); h.scan(20); h.scan(3); same_as_c("progman_menu_options", h.hash());
    h.scan(0x17); h.key('\t'); same_as_c("progman_tab", h.hash());
    h.scan(20); h.scan(3); h.scan(3); h.key('t'); same_as_c("progman_tile", h.hash());
    h.mv(120, 60, 0); h.mv(120, 60, 1); h.mv(120, 60, 0); same_as_c("progman_click_icon", h.hash());
}

use nova_clients::logwin::LogWin;
use nova_clients::terminal::Terminal;
use nova_gui::fake::FakeLog;

#[test]
fn terminal_matches_c() {
    let mut h = H::new(|g| Terminal::open(g, FakeHost::new()).unwrap());
    same_as_c("terminal_start", h.hash());
    h.text("ver\r"); h.text("echo hello world\r"); h.text("dir\r");
    same_as_c("terminal_commands", h.hash());
    h.text("echo abcd"); h.scan(4); h.scan(4);
    same_as_c("terminal_editing", h.hash());
    h.key('\u{8}'); h.scan(5); h.scan(8); h.text("Y");
    same_as_c("terminal_edited", h.hash());
    h.scan(0x17); h.text("long\r"); h.scan(9); h.scan(9);
    same_as_c("terminal_scrolled", h.hash());
    h.scan(10); h.scan(10); h.scan(10); h.text("wide\r");
    same_as_c("terminal_wrapped", h.hash());
    let w = h.win();
    h.gui.user_resize(w, 200, 100); h.pump();
    same_as_c("terminal_small", h.hash());
}

/// The 60 entries the C log window was fed when the reference hashes were made.
pub fn seeded_log() -> FakeLog {
    let msgs = ["Nova starting", "volume loaded: 41 files", "file table nearly full", "start \"hello\" (3182 bytes)", "command: dir",
        "mode 2 set: 1920x1200", "USB tablet found: HID interface 1", "client task 1 started: /apps/progman", "run_command \"dir\"", "winmine: started"];
    let mut l = FakeLog::new();
    for i in 0..60u32 {
        let level = if i % 17 == 5 { 1 } else if i % 11 == 3 { 2 } else if i == 20 { 0 } else if i % 5 == 1 { 4 } else { 3 };
        l.add(137 * (i + 1), (i % 10) as u8, level, msgs[(i % 10) as usize]);
    }
    l
}

#[test]
fn log_console_matches_c() {
    let mut h = H::new(|g| LogWin::open(g, seeded_log()).ok().unwrap());
    same_as_c("logwin_start", h.hash());
    h.key('3'); same_as_c("logwin_warning", h.hash());
    h.key('6'); h.scan(5); h.scan(10); same_as_c("logwin_scrolled", h.hash());
    h.scan(6); h.click(174, 10); h.click(174, 10); same_as_c("logwin_facility", h.hash());
    h.rclick(54, 10); h.click(300, 10); same_as_c("logwin_level_unfollow", h.hash());
    h.click(548, 200); same_as_c("logwin_scrollbar", h.hash());
    h.click(340, 10); same_as_c("logwin_cleared", h.hash());
}
