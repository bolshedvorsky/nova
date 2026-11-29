//! Harness: the Rust twin of tests/host_logview.c. A fake kernel log of 40 entries; every time the viewer sleeps one more
//! "live" entry arrives (that is how follow mode is tested), the fake screen is 100x30 and keys come from a script.
#![allow(dead_code)]
use nova_tui::testing::MemPlatform;
use nova_tui::Console;
use rlogview_core::model::{Entry, LogSource};
use std::cell::RefCell;
use std::rc::Rc;

pub const FACILITIES: [&str; 10] = ["kernel", "disk", "fs", "exec", "shell", "display", "input", "gui", "posix", "app"];
const MSGS: [&str; 10] = ["Nova starting", "volume loaded: 41 files", "ext table full", "start \"hello\" (3182 bytes)", "command: dir",
    "mode 2 set: 1920x1200", "USB tablet found: HID interface 1", "client task 1 started: /apps/progman", "run_command \"dir\"", "winmine: started"];

pub struct FakeLog { pub entries: Vec<Entry>, floor: usize, fake_ms: u32, live: usize, sink: Option<Rc<RefCell<String>>>, pub sleeps: usize,
                     pub facilities: usize }

impl FakeLog {
    pub fn new(sink: Option<Rc<RefCell<String>>>) -> FakeLog {
        let mut l = FakeLog { entries: Vec::new(), floor: 0, fake_ms: 0, live: 0, sink, sleeps: 0, facilities: 10 };
        for i in 0..40usize {
            let lvl = if i % 17 == 5 { 1 } else if i % 11 == 3 { 2 } else if i == 20 { 0 } else if i % 5 == 1 { 4 } else if i % 13 == 7 { 5 } else { 3 };
            l.add((i % 10) as u8, lvl, MSGS[i % 10]);
        }
        l
    }

    pub fn add(&mut self, fac: u8, level: u8, text: &str) {
        let seq = self.entries.len() as u64;
        self.entries.push(Entry { seq, ms: self.fake_ms, facility: fac, level, text: text.to_string() });
        self.fake_ms += 137;
    }
}

impl LogSource for FakeLog {
    fn read(&mut self, cursor: u64, max: usize) -> (Vec<Entry>, u64) {
        let seq = (cursor as usize).max(self.floor);
        let got: Vec<Entry> = self.entries.iter().skip(seq).take(max).cloned().collect();
        let next = (seq + got.len()) as u64;
        (got, next)
    }
    fn facility(&mut self, i: usize) -> Option<String> { if i < self.facilities { Some(FACILITIES[i].to_string()) } else { None } }
    fn clear(&mut self) {
        self.floor = self.entries.len();
        if let Some(s) = &self.sink { s.borrow_mut().push_str(&format!("[kernel: log cleared at entry {}]\n", self.entries.len())); }
    }
    fn sleep(&mut self) {
        self.sleeps += 1;
        self.live += 1;
        let t = format!("live entry {}", self.live);
        self.add(9, 3, &t);
    }
}

pub struct Session { pub out: String, pub exit: rlogview_core::Exit, pub restored: usize, pub log: FakeLog }

/// One scripted session on a `cols`x`rows` fake screen; `out` is what the C harness prints (dumps, kernel notes).
pub fn session_on(keys: &str, px: (u32, u32), scale: u32) -> Session {
    let sink = Rc::new(RefCell::new(String::new()));
    let mut p = MemPlatform::new(px.0, px.1).with_script(keys);
    p.sink = Some(sink.clone());
    p.poll_fallback = true;
    let mut con = Console::with_scale(p, scale);
    let mut log = FakeLog::new(Some(sink.clone()));
    let exit = rlogview_core::run(&mut con, &mut log);
    con.close();
    let restored = con.platform().restored;
    let out = sink.borrow().clone();
    Session { out, exit, restored, log }
}

/// 100x30 cells, like the C harness.
pub fn session(keys: &str) -> Session { session_on(keys, (1200, 540), 2) }

pub fn golden(name: &str) -> String {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/cases").join(name);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {}", p.display(), e))
}

/// Dumps of a run: each block of rows ending in "-----"; rows with the colour prefix `[1F] ` keep it.
pub fn dumps(out: &str) -> Vec<Vec<String>> {
    let mut v = Vec::new();
    let mut cur = Vec::new();
    for l in out.lines() {
        if l == "-----" { v.push(std::mem::take(&mut cur)); }
        else if l.len() >= 3 && l[..2].trim().parse::<usize>().is_ok() && l.as_bytes()[2] == b' ' { cur.push(l[3..].to_string()); }
    }
    v
}
