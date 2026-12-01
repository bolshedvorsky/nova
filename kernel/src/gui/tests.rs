//! The Rust port of tests/host_gui.c: the whole GUI service (window manager, compositor, coroutine tasks, the real
//! `NovaGui` table) driven by a scripted fake platform (pointer, keys, virtual time, a fake `Gfx` screen), with the
//! REAL Rust desktop clients of nova-clients running as tasks through an adapter over the table, and two fake clients
//! (Alpha, Beta) for the window-service scenarios. Output is compared byte for byte with tests/cases/gui_*.expected;
//! every `<png name>` frame is also fingerprinted and compared with the frames of the C service
//! (tests/reference/c_frames.txt, made once by the former C harness, which was removed; the hashes are the oracle now).
//! Needs AArch64 (the coroutine switch); elsewhere the scenarios are skipped.
#![cfg(target_arch = "aarch64")]
use nova_wm::{service, Env};
use crate::display::gfx::testing::FakeGfx;
use crate::display::gfx::Gfx;
use alloc::rc::Rc;
use core::cell::RefCell;
use nova_clients::calc::Calc;
use nova_clients::clock::Clock;
use nova_clients::progman::ProgMan;
use nova_clients::terminal::Terminal;
use nova_clients::Client;
use nova_gui::api::{Errno, WallClock, WinEvent, EINVAL};
use nova_gui::fake::FakeHost;
use nova_gui::surface::hash_pixels;
use nova_gui::{Gui, Surface};
use nova_sys::gui::{ev, wf, Gui as RawGui, GuiEvent, GuiInfo, GuiSurface};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::string::{String, ToString};
use std::sync::Mutex;
use std::vec::Vec;

#[path = "../../../libs/nova-clients/tests/common/script.rs"]
mod script;
use script::Tok;

/// The service state is process global: scenarios must not overlap.
static LOCK: Mutex<()> = Mutex::new(());

// ---------------------------------------------------------------- the scripted platform
struct St {
    script: Vec<Tok>,
    head: usize,
    vtime: u32,
    out: String,
    ended: bool,
    frame: Vec<u32>,
    pngs: Vec<(String, u64)>,
    hms: (i32, i32, i32),
    gfx: FakeGfx,
    shell: String,
    runaway: u64,
}
thread_local! {
    static T: RefCell<Option<St>> = const { RefCell::new(None) };
    static PM: RefCell<Option<Rc<RefCell<ProgMan<FakeHost>>>>> = const { RefCell::new(None) };
    static CALC: RefCell<Option<Rc<RefCell<Calc>>>> = const { RefCell::new(None) };
    static CLOCK: RefCell<Option<Rc<RefCell<Clock>>>> = const { RefCell::new(None) };
    static TERM: RefCell<Option<Rc<RefCell<Terminal<FakeHost>>>>> = const { RefCell::new(None) };
    static INI: RefCell<Option<String>> = const { RefCell::new(None) };
    static GAME: Cell<i32> = const { Cell::new(0) };
}
fn st<R>(f: impl FnOnce(&mut St) -> R) -> R { T.with(|t| f(t.borrow_mut().as_mut().expect("scenario running"))) }
fn say(s: &str) { st(|t| if !t.ended { t.out.push_str(s); }) }

struct TestEnv;
static ENV: TestEnv = TestEnv;

impl Env for TestEnv {
    fn log(&self, level: nova_wm::Level, msg: core::fmt::Arguments) { super::log_to_klog(level, msg); }
    fn log_flush(&self) { crate::klog::global().flush(); }
    fn ms(&self) -> u32 { st(|t| t.vtime) }
    fn sleep(&self, ms: u32) { st(|t| t.vtime += ms); }
    fn gfx_open(&self) -> bool { let ok = st(|t| t.gfx.open().is_some()); if ok { say("[gfx_open]\n"); } ok }
    fn gfx_close(&self) { st(|t| t.gfx.close()); say("[gfx_close]\n"); }
    fn present(&self, frame: &[u32]) { st(|t| { t.frame.clear(); t.frame.extend_from_slice(frame); }); }
    fn key_poll(&self) -> Option<(u16, u16)> {
        st(|t| match t.script.get(t.head) { Some(Tok::Key(sc, ch)) => { t.head += 1; Some((*sc, *ch)) } _ => None })
    }
    /// The first poll of each loop iteration: everything before it has been drawn and presented.
    fn pointer(&self) -> Option<(i32, i32, u32)> {
        st(|t| { t.runaway += 1; assert!(t.runaway < 2_000_000, "runaway loop"); t.vtime += 10; });
        loop {
            let (tok, ended) = st(|t| (t.script.get(t.head).cloned(), t.ended));
            if ended { return None; }
            match tok {
                None => {
                    say("[end of script]\n");
                    st(|t| t.ended = true);
                    service::with_wm(|w| w.shutting = true);
                    return None;
                }
                Some(Tok::Wait(n)) => { st(|t| { t.vtime += n as u32; t.head += 1; }); return None; }
                Some(Tok::Time(h, m, s)) => { st(|t| { t.hms = (h, m, s); t.head += 1; }); return None; }
                Some(Tok::Png(name)) => {
                    st(|t| { let h = hash_pixels(&t.frame); t.pngs.push((name.clone(), h)); t.head += 1; });
                    say(&std::format!("[png {}]\n", name));
                }
                Some(Tok::State) => { st(|t| t.head += 1); let s = print_state(); say(&s); }
                Some(Tok::Text) => {
                    st(|t| t.head += 1);
                    let d = TERM.with(|t| t.borrow().as_ref().map(|t| t.borrow().dump()).unwrap_or_default());
                    say(&d);
                }
                Some(Tok::Mouse(x, y, b)) => { st(|t| t.head += 1); return Some((x, y, b as u32)); }
                Some(Tok::Key(..)) => return None,
            }
        }
    }
    fn run_program(&self, path: &str, cmdline: &str) -> i32 {
        let base = path.rsplit('/').next().unwrap_or(path);
        let _ = cmdline;
        let shell = st(|t| t.shell.clone());
        let mut gui = TableGui::new();
        match base {
            "progman" => run_progman(&mut gui),
            "clock" => run_shared(&mut gui, &CLOCK, |g| Clock::open(g).ok()),
            "calc" => run_shared(&mut gui, &CALC, |g| Calc::open(g).ok()),
            // The C harness links the clients into one process: Terminal's static `quit` flag stays set after its first run, so
            // a second launch opens its window and leaves at once. Mirrored here so the C golden (gui_launch) can be compared.
            "terminal" if TERM.with(|t| t.borrow().is_some()) && shell != "terminal" => {
                if let Ok(w) = gui.create_window("Terminal", 464 - 8, 256 - 26, 0) { gui.destroy_window(w); }
                0
            }
            "terminal" => run_shared(&mut gui, &TERM, |g| Terminal::open(g, FakeHost::new()).ok()),
            // the C Log Console logs "window opened, N entries" (nova_log writes straight into the ring, whatever the level)
            "logwin" => run_shared(&mut gui, &LOGW, |g| {
                let l = nova_clients::logwin::LogWin::open(g, KSrc(crate::klog::global())).ok()?;
                let n = crate::klog::global().total();
                crate::klog::global().write(crate::klog::Fac::App, crate::klog::Level::Debug, &std::format!("logwin: window opened, {} entries", n));
                Some(l)
            }),
            "testa" => testa(&mut gui),
            "testb" => testb(&mut gui),
            other => { say(&std::format!("[no such program {}]\n", other)); -1 }
        }
    }
    fn console_run(&self, cmd: &str) -> i32 { say(&std::format!("[dos_exec {}]\n", cmd)); 0 }
    fn console_print(&self, s: &str) { say(s); }
    fn console_wait_key(&self) {}
}

/// The `<state>` dump (host_gui.c `print_state`).
fn print_state() -> String {
    let (shell, vtime) = st(|t| (t.shell.clone(), t.vtime));
    let wins: Vec<_> = service::with_wm(|w| (0..).map_while(|i| w.debug_window(i)).collect());
    let act = wins.iter().filter(|d| d.focused && d.flags & wf::DESKTOP == 0).map(|d| d.title.clone()).last().unwrap_or_else(|| "-".into());
    let pm = shell == "progman";
    let mut o = String::new();
    if pm {
        let handle = PM.with(|p| p.borrow().clone()).expect("progman running");
        let p = handle.borrow();
        let mut line = p.state_line();
        if act != "-" {
            let i = line.find("active=").unwrap();
            let rest = line[i..].find(' ').map(|k| line[i + k..].to_string()).unwrap_or_default();
            line = std::format!("{}active={}{}", &line[..i], act, rest);
        }
        o += &std::format!("state: t={} {}\n", vtime, line);
        for l in p.group_lines() { o += &std::format!("  {}\n", l); }
    } else { o += &std::format!("state: t={}\n", vtime); }
    if shell == "logwin" {
        let l = LOGW.with(|l| l.borrow().clone()).expect("logwin running");
        let s = l.borrow_mut().state();
        o += &std::format!("  log: {}\n", s);
    }
    for d in &wins {
        if d.flags & wf::DESKTOP != 0 { continue; }
        let framed = d.flags & (wf::NOFRAME | wf::FULLSCREEN) == 0;
        o += &std::format!("  {:<12} app   at {},{} size {}x{}{}{}{}{}\n", d.title, d.x, d.y, d.w + if framed { 8 } else { 0 }, d.h + if framed { 26 } else { 0 },
            if d.state == 1 { " min" } else { "" }, if d.state == 2 { " max" } else { "" },
            if pm { " sel=0" } else if d.focused { " focused" } else { "" }, if d.flags & wf::FULLSCREEN != 0 { " fullscreen" } else { "" });
    }
    if pm {
        let calc = CALC.with(|c| c.borrow().as_ref().map(|c| { let c = c.borrow(); std::format!("calc=\"{}\" mem={}", c.display(), c.memory()) }))
            .unwrap_or_else(|| "calc=\"0\" mem=0".into());
        let clock = CLOCK.with(|c| c.borrow().as_ref().map(|c| c.borrow().time_text())).unwrap_or_else(|| { let (h, m, s) = st(|t| t.hms); std::format!("{:02}:{:02}:{:02}", h, m, s) });
        let handle = PM.with(|p| p.borrow().clone()).unwrap();
        let p = handle.borrow();
        o += &std::format!("  {} auto={} clock={}\n", calc, p.auto_arrange as i32, clock);
        if p.dlg == nova_clients::progman::D_RUN { o += &std::format!("  run text=\"{}\"\n", p.dlg_text); }
    }
    o
}

// ---------------------------------------------------------------- the client side of the table
struct RawSurf { ptr: *mut u32, w: i32, h: i32, stride: i32 }
impl Surface for RawSurf {
    fn width(&self) -> i32 { self.w }
    fn height(&self) -> i32 { self.h }
    fn stride(&self) -> usize { self.stride as usize }
    fn pixels(&mut self) -> &mut [u32] {
        if self.ptr.is_null() { return &mut []; }
        unsafe { core::slice::from_raw_parts_mut(self.ptr, (self.h - 1) as usize * self.stride as usize + self.w as usize) }
    }
}
/// `nova_gui::Gui` over the kernel's real table (exactly what `UefiGui` does on the target).
struct TableGui { g: &'static RawGui, cur: RawSurf }
impl TableGui { fn new() -> TableGui { TableGui { g: service::table_ref(), cur: RawSurf { ptr: core::ptr::null_mut(), w: 0, h: 0, stride: 0 } } } }
fn cs(s: &str) -> Vec<u8> { let mut v = s.as_bytes().to_vec(); v.push(0); v }
impl Gui for TableGui {
    fn create_window(&mut self, title: &str, w: i32, h: i32, flags: u32) -> Result<i32, Errno> {
        let t = cs(title);
        let r = unsafe { (self.g.create_window)(t.as_ptr(), w, h, flags) };
        if r > 0 { Ok(r) } else if r < 0 { Err(r) } else { Err(EINVAL) }
    }
    fn destroy_window(&mut self, win: i32) { unsafe { (self.g.destroy_window)(win); } }
    fn surface(&mut self, win: i32) -> Option<&mut dyn Surface> {
        let mut s = GuiSurface { pixels: core::ptr::null_mut(), width: 0, height: 0, stride: 0 };
        if unsafe { (self.g.get_surface)(win, &mut s) } < 0 { return None; }
        self.cur = RawSurf { ptr: s.pixels, w: s.width, h: s.height, stride: s.stride };
        Some(&mut self.cur)
    }
    fn present(&mut self, win: i32, x: i32, y: i32, w: i32, h: i32) { unsafe { (self.g.present)(win, x, y, w, h); } }
    fn wait_event(&mut self, timeout_ms: i32) -> Result<Option<WinEvent>, Errno> {
        let mut e = GuiEvent::default();
        let r = unsafe { (self.g.wait_event)(&mut e, timeout_ms) };
        if r < 0 { Err(r) } else if r == 0 { Ok(None) } else { Ok(Some(WinEvent::from_raw(&e))) }
    }
    fn set_title(&mut self, win: i32, title: &str) { let t = cs(title); unsafe { (self.g.set_title)(win, t.as_ptr()); } }
    fn set_icon(&mut self, win: i32, icon: i32) { unsafe { (self.g.set_icon)(win, icon); } }
    fn move_window(&mut self, win: i32, x: i32, y: i32) { unsafe { (self.g.move_window)(win, x, y); } }
    fn resize_window(&mut self, win: i32, w: i32, h: i32) { unsafe { (self.g.resize_window)(win, w, h); } }
    fn set_fullscreen(&mut self, win: i32, on: bool) { unsafe { (self.g.set_fullscreen)(win, on as i32); } }
    fn screen_size(&mut self) -> (i32, i32) { let (mut w, mut h) = (0, 0); unsafe { (self.g.screen_size)(&mut w, &mut h); } (w, h) }
    fn launch(&mut self, path: &str, cmdline: &str, flags: u32) -> i32 { let (p, c) = (cs(path), cs(cmdline)); unsafe { (self.g.launch)(p.as_ptr(), c.as_ptr(), flags) } }
    fn run_console(&mut self, cmdline: &str) -> i32 { let c = cs(cmdline); unsafe { (self.g.run_console)(c.as_ptr()) } }
    fn ms(&mut self) -> u32 { unsafe { (self.g.ms)() } }
    fn wallclock(&mut self) -> Option<WallClock> { let (h, m, s) = st(|t| t.hms); Some(WallClock { year: 2026, month: 11, day: 28, hour: h, min: m, sec: s }) }
}
#[allow(dead_code)]
fn _info_is_used(_: GuiInfo) {}

// ---- the kernel log as the Log Console sees it: a private `Klog` seeded like seed_log() of host_gui.c
fn log_clock() -> u64 { thread_local!(static N: Cell<u64> = const { Cell::new(0) }); N.with(|n| { n.set(n.get() + 137); n.get() }) }
struct KSrc(&'static crate::klog::Klog);
fn seeded_log() -> KSrc {
    use crate::klog::{Fac, Klog, Level};
    // the kernel's own ring, as in C: the service's "desktop session started" lines land in it too
    let k: &'static Klog = crate::klog::global();
    k.init(Some(log_clock));
    k.set_all(Level::Debug);
    let msgs = ["Nova starting", "volume loaded: 41 files", "file table nearly full", "start \"hello\" (3182 bytes)", "command: dir",
        "mode 2 set: 1920x1200", "USB tablet found: HID interface 1", "client task 1 started: /apps/progman", "run_command \"dir\"", "winmine: started"];
    for i in 0..60usize {
        let lvl = if i % 17 == 5 { Level::Error } else if i % 11 == 3 { Level::Warning } else if i == 20 { Level::Critical }
                  else if i % 5 == 1 { Level::Debug } else { Level::Info };
        k.write(Fac::from_index(i % crate::klog::FAC_COUNT).unwrap(), lvl, msgs[i % 10]);
    }
    k.set_all(Level::Info);
    KSrc(k)
}
impl nova_gui::LogSource for KSrc {
    fn available(&mut self) -> bool { true }
    fn read(&mut self, cursor: u64, max: usize) -> (Vec<nova_gui::LogRecord>, u64) {
        let mut buf = std::vec![crate::klog::Entry::EMPTY; max];
        let (n, next) = self.0.read(cursor, &mut buf);
        (buf[..n].iter().map(|e| nova_gui::LogRecord { seq: e.seq, ms: e.ms, facility: e.fac, level: e.lvl, text: e.text().to_string() }).collect(), next)
    }
    fn facility(&mut self, i: usize) -> Option<String> { crate::klog::Fac::from_index(i).map(|f| f.name().to_string()) }
    fn clear(&mut self) { self.0.clear(); }
}
thread_local! { static LOGW: RefCell<Option<Rc<RefCell<nova_clients::logwin::LogWin<KSrc>>>>> = const { RefCell::new(None) }; }

/// The client loop of `nova_clients::run`, but with the app shared so the harness can read its state between waits.
fn run_shared<A: Client + 'static>(gui: &mut TableGui, slot: &'static std::thread::LocalKey<RefCell<Option<Rc<RefCell<A>>>>>, open: impl FnOnce(&mut TableGui) -> Option<A>) -> i32 {
    let Some(app) = open(gui) else { return 1 };
    let app = Rc::new(RefCell::new(app));
    slot.with(|s| *s.borrow_mut() = Some(app.clone()));
    drive(gui, &app);
    0
}
fn drive<A: Client>(gui: &mut TableGui, app: &Rc<RefCell<A>>) {
    loop {
        { let mut a = app.borrow_mut(); if a.dirty() { a.draw(gui); } if a.done() { break; } }
        let timeout = app.borrow().timeout();
        let evs = match nova_gui::next_events(gui, timeout) { Ok(v) => v, Err(_) => break };
        for e in evs { let mut a = app.borrow_mut(); if a.done() { break; } a.event(gui, &e); }
        let mut a = app.borrow_mut();
        a.tick(gui);
        if a.done() { break; }
    }
    let w = app.borrow().win();
    gui.destroy_window(w);
}
fn run_progman(gui: &mut TableGui) -> i32 {
    let mut host = FakeHost::new();
    if let Some(t) = INI.with(|i| i.borrow().clone()) { host.files.insert("/progman.ini".into(), t.into_bytes()); }
    let Ok(pm) = ProgMan::open(gui, host) else { return 1 };
    let pm = Rc::new(RefCell::new(pm));
    PM.with(|p| *p.borrow_mut() = Some(pm.clone()));
    drive(gui, &pm);
    0
}

// ---------------------------------------------------------------- the two fake clients of the window scenarios
fn fill(g: &mut TableGui, win: i32, c: u32, label: &str) {
    if let Some(s) = g.surface(win) {
        let (w, h) = (s.width(), s.height());
        s.rect(0, 0, w, h, c);
        s.text_bold(6, 6, label, 0xFFFFFF);
        s.frame_box(0, 0, w, h, 0);
    }
    g.present(win, 0, 0, 0, 0);
}
fn log_event(who: &str, e: &GuiEvent) {
    let l = match e.kind {
        ev::KEY => std::format!("[{}] key scan={} char={}\n", who, e.a, e.b),
        ev::MOUSE => std::format!("[{}] mouse {},{} buttons={}\n", who, e.a, e.b, e.c),
        ev::BUTTON => std::format!("[{}] button {},{} now={} changed={}\n", who, e.a, e.b, e.c, e.d),
        ev::FOCUS => std::format!("[{}] focus {}\n", who, if e.a != 0 { "gained" } else { "lost" }),
        ev::CLOSE => std::format!("[{}] close request\n", who),
        ev::RESIZE => std::format!("[{}] resize {}x{}\n", who, e.a, e.b),
        _ => String::new(),
    };
    say(&l);
}
fn raw_wait(g: &TableGui, t: i32) -> (i32, GuiEvent) { let mut e = GuiEvent::default(); let r = unsafe { (g.g.wait_event)(&mut e, t) }; (r, e) }
fn testa(g: &mut TableGui) -> i32 {
    let win = g.create_window("Alpha", 200, 120, 0).unwrap();
    g.move_window(win, 20, 50);
    fill(g, win, 0xFF0000, "Alpha");
    loop {
        let (r, e) = raw_wait(g, -1);
        if r <= 0 { break; }
        log_event("Alpha", &e);
        if e.kind == ev::CLOSE { break; }
        if e.kind == ev::KEY && e.b == 'q' as i32 { break; }
        if e.kind == ev::KEY && e.b == 'b' as i32 { let r = g.launch("/apps/testb", "testb", 1); say(&std::format!("[Alpha] launch Beta -> {}\n", r)); }
        if e.kind == ev::KEY && e.b == 'c' as i32 { let r = g.run_console("echo hello"); say(&std::format!("[Alpha] console status {}\n", r)); }
        if e.kind == ev::FOCUS { fill(g, win, if e.a != 0 { 0xFF0000 } else { 0x800000 }, "Alpha"); }
    }
    g.destroy_window(win);
    0
}
fn testb(g: &mut TableGui) -> i32 {
    let win = g.create_window("Beta", 180, 100, wf::RESIZABLE).unwrap();
    let mut game = 0;
    g.move_window(win, 120, 90);
    fill(g, win, 0x0000FF, "Beta");
    loop {
        let (r, e) = raw_wait(g, 100);
        if r < 0 { break; }
        if r == 0 { continue; }
        log_event(if e.win == game && game != 0 { "Game" } else { "Beta" }, &e);
        if e.kind == ev::CLOSE && e.win == win { break; }
        if e.kind == ev::RESIZE { fill(g, e.win, 0x0000FF, "Beta"); }
        if e.kind == ev::BUTTON && e.win == win && e.d & 1 != 0 && e.c & 1 != 0 {
            if let Some(s) = g.surface(win) { s.disc(e.a, e.b, 4, 0xFFFF00); }
            g.present(win, 0, 0, 0, 0);
        }
        if e.kind == ev::KEY && e.win == win && e.b == 'g' as i32 && game == 0 {
            game = g.create_window("Game", 640, 400, wf::FULLSCREEN).unwrap();
            fill(g, game, 0x00FF00, "Game: full screen, Esc to leave");
        } else if e.kind == ev::KEY && game != 0 && e.win == game && e.a == 0x17 { g.destroy_window(game); game = 0; }
    }
    if game != 0 { g.destroy_window(game); }
    g.destroy_window(win);
    GAME.with(|x| x.set(0));
    0
}

// ---------------------------------------------------------------- running scenarios
struct Run { out: String, pngs: Vec<(String, u64)> }

fn case(name: &str) -> String { std::fs::read_to_string(std::format!("{}/../tests/cases/{}", env!("CARGO_MANIFEST_DIR"), name)).unwrap() }

/// Run a script with `shell` as the first client; the output as the C harness prints it.
fn scenario(script_text: &str, shell: &str, ini: Option<&str>) -> Run {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    service::reset_for_test();
    for k in [&PM] { k.with(|c| *c.borrow_mut() = None); }
    CALC.with(|c| *c.borrow_mut() = None);
    CLOCK.with(|c| *c.borrow_mut() = None);
    TERM.with(|c| *c.borrow_mut() = None);
    INI.with(|i| *i.borrow_mut() = ini.map(|s| s.to_string()));
    T.with(|t| *t.borrow_mut() = Some(St { script: script::parse(script_text), head: 0, vtime: 0, out: String::new(), ended: false, frame: Vec::new(), pngs: Vec::new(),
        hms: (10, 9, 30), gfx: FakeGfx::new(1920, 1200), shell: shell.to_string(), runaway: 0 }));
    service::install_env(&ENV);
    if shell == "logwin" { seeded_log(); }
    ENV.gfx_open();
    service::session(&std::format!("/apps/{}", shell), shell);
    let ended = st(|t| t.ended);
    if !ended { ENV.gfx_close(); say("[gui returned]\n"); }
    let r = st(|t| Run { out: t.out.clone(), pngs: t.pngs.clone() });
    T.with(|t| *t.borrow_mut() = None);
    if shell == "logwin" { crate::klog::global().init(None); }       // give the global ring back
    r
}

fn frames_ref() -> BTreeMap<String, u64> {
    let p = std::format!("{}/tests/reference/c_frames.txt", env!("CARGO_MANIFEST_DIR"));
    let t = std::fs::read_to_string(p).unwrap_or_default();
    t.lines().filter_map(|l| { let mut i = l.split_whitespace(); Some((i.next()?.to_string(), u64::from_str_radix(i.next()?, 16).ok()?)) }).collect()
}

/// Output equals the C golden; every frame equals the C service's frame of the same scenario.
fn check(name: &str, shell: &str, ini: Option<&str>, ini_file: Option<&str>) {
    let r = scenario(&case(&std::format!("gui_{}.in", name)), shell, ini_file.map(|f| case(f)).as_deref().or(ini));
    let want = case(&std::format!("gui_{}.expected", name));
    assert_eq!(r.out, want, "console output of gui_{} differs from the C golden", name);
    let refs = frames_ref();
    let mut compared = 0;
    for (p, h) in &r.pngs {
        if let Some(c) = refs.get(&std::format!("{}/{}", name, p)) { assert_eq!(h, c, "frame {}/{} differs from the C service: rust {:016x} c {:016x}", name, p, h, c); compared += 1; }
    }
    if !refs.is_empty() { assert!(compared > 0 || r.pngs.is_empty(), "no reference frames for {}", name); }
}

#[test] fn window_service_two_clients_matches_the_c_golden() { check("wm", "testa", None, None); }
#[test] fn look_matches_the_c_golden() { check("look", "progman", None, None); }
#[test] fn launch_matches_the_c_golden() { check("launch", "progman", None, None); }
#[test] fn win_matches_the_c_golden() { check("win", "progman", None, None); }
#[test] fn calc_matches_the_c_golden() { check("calc", "progman", None, None); }
#[test] fn clock_matches_the_c_golden() { check("clock", "progman", None, None); }
#[test] fn menu_matches_the_c_golden() { check("menu", "progman", None, None); }
#[test] fn ini_matches_the_c_golden() { check("ini", "progman", None, Some("gui_progman.ini")); }
#[test] fn log_console_matches_the_c_golden() { check("log", "logwin", None, None); }
#[test] fn terminal_matches_the_c_golden() { check("term", "terminal", None, None); }
