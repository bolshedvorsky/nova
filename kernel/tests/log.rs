//! The `/nova.log` sink, the nova.ini log keys and the `log` command on a fake volume: a port of tests/host_log.c.
//! The `log` command's output is compared with tests/cases/log.expected (the C kernel's golden file), byte for byte.
//! The fake volume is flat (names in the root), models appends through `seek_end`, counts write calls and can be told to
//! fail writes or opens. One sequential test, like the C program: later stages depend on the state of the earlier ones.
use nova_kernel::io::testing::TestIo;
use nova_kernel::klog::{Entry, Fac, Klog, Level, Target, SLOTS};
use nova_kernel::logcmd::{self, LogEnv};
use nova_kernel::logfile::{self, Logfile, Mode, VolFile, Volume};
use nova_kernel::klog_at;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

// ---- the fake volume
type Data = Rc<RefCell<Vec<u8>>>;
#[derive(Default)]
struct Inner { files: RefCell<Vec<(String, Data)>>, write_calls: Cell<u32>, fail_write: Cell<bool>, fail_open: Cell<bool> }
#[derive(Clone, Default)]
struct Vol(Rc<Inner>);
struct File { vol: Rc<Inner>, name: String, data: Data, pos: usize }

impl Vol {
    fn find(&self, name: &str) -> Option<Data> { self.0.files.borrow().iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, d)| d.clone()) }
    fn put(&self, name: &str, text: &str) { self.remove(name); self.0.files.borrow_mut().push((name.to_string(), Rc::new(RefCell::new(text.as_bytes().to_vec())))); }
    fn content(&self, name: &str) -> Option<String> { self.find(name).map(|d| String::from_utf8_lossy(&d.borrow()).into_owned()) }
    fn writes(&self) -> u32 { self.0.write_calls.get() }
}
impl VolFile for File {
    fn read(&mut self, buf: &mut [u8]) -> Option<usize> {
        let d = self.data.borrow();
        let n = d.len().saturating_sub(self.pos).min(buf.len());
        buf[..n].copy_from_slice(&d[self.pos..self.pos + n]); self.pos += n; Some(n)
    }
    fn write(&mut self, data: &[u8]) -> bool {
        self.vol.write_calls.set(self.vol.write_calls.get() + 1);
        if self.vol.fail_write.get() { return false; }
        let mut d = self.data.borrow_mut();
        if self.pos + data.len() > d.len() { d.resize(self.pos + data.len(), 0); }
        d[self.pos..self.pos + data.len()].copy_from_slice(data); self.pos += data.len(); true
    }
    fn seek_end(&mut self) { self.pos = self.data.borrow().len(); }
    fn delete(self: Box<Self>) { self.vol.files.borrow_mut().retain(|(n, _)| !n.eq_ignore_ascii_case(&self.name)); }
}
impl Volume for Vol {
    fn available(&self) -> bool { true }
    fn open(&self, name: &str, mode: Mode) -> Option<Box<dyn VolFile>> {
        if self.0.fail_open.get() { return None; }
        let data = match self.find(name) {
            Some(d) => d,
            None if mode == Mode::Create => { self.put(name, ""); self.find(name).unwrap() }
            None => return None,
        };
        Some(Box::new(File { vol: self.0.clone(), name: name.to_string(), data, pos: 0 }))
    }
}

// ---- the environment of the sink (a plain `fn(&Klog)` cannot capture)
thread_local! {
    static NOW: Cell<u64> = const { Cell::new(0) };
    static SINK_ENV: Cell<Option<(&'static Logfile, &'static Vol)>> = const { Cell::new(None) };
}
fn clock() -> u64 { NOW.with(|n| { n.set(n.get() + 7); n.get() }) }
fn sink(k: &Klog) { if let Some((f, v)) = SINK_ENV.with(|s| s.get()) { f.flush(k, v); } }

struct T { log: &'static Klog, file: &'static Logfile, vol: &'static Vol }
impl T {
    fn new() -> T {
        let t = T { log: Box::leak(Box::new(Klog::new())), file: Box::leak(Box::new(Logfile::new())), vol: Box::leak(Box::new(Vol::default())) };
        SINK_ENV.with(|s| s.set(Some((t.file, t.vol))));
        t
    }
    fn init_file(&self) { let ini = self.vol.content("etc/nova.ini").unwrap_or_default(); self.file.init(self.log, self.vol, &ini, sink); }
    fn run(&self, io: &mut TestIo, line: &str) {
        io.out.push_str(&format!("> {}\n", line));
        let (name, args) = line.split_once(' ').unwrap_or((line, ""));
        assert!(name == "log" || name == "dmesg");
        logcmd::run(&LogEnv { log: self.log, file: self.file, vol: self.vol }, io, args);
    }
}

fn count(hay: &str, needle: &str) -> usize { hay.matches(needle).count() }

fn sink_tests(t: &T) {
    let (log, file, vol) = (t.log, t.file, t.vol);
    vol.put("var/log/nova.log", "old boot line\n");
    vol.put("etc/nova.ini", "theme=blue\nloglevel=warning\nlog.disk=debug\nlogfile=info\n");
    log.init(Some(clock));
    klog_at!(log, Fac::Kernel, Level::Info, "dropped by the default");        // logged before the ini is read (default level info)
    t.init_file();                                                           // applies nova.ini, rotates, writes the boot entries
    assert!(log.level(Target::Default) == Level::Warning && log.level(Target::Fac(Fac::Disk)) == Level::Debug);
    assert_eq!(vol.content("var/log/nova.log.1").as_deref(), Some("old boot line\n"));    // the previous log was moved aside
    let l = vol.content("var/log/nova.log").unwrap();
    assert!(l.contains("dropped by the default") && l.contains("previous log moved to /var/log/nova.log.1"));
    let w0 = vol.writes();
    for i in 0..40 { klog_at!(log, Fac::Disk, Level::Info, "entry {}", i); }
    assert_eq!(vol.writes(), w0);                                            // batched: nothing is written per message
    klog_at!(log, Fac::Fs, Level::Info, "filtered: fs is at warning");
    klog_at!(log, Fac::Fs, Level::Warning, "fs warning");
    log.flush();
    assert_eq!(vol.writes(), w0 + 1);                                        // one write for the whole batch
    let l = vol.content("var/log/nova.log").unwrap();
    assert!(l.contains("entry 0\n") && l.contains("entry 39\n") && l.contains("fs warning") && !l.contains("filtered"));
    assert_eq!(count(&l, "entry 7\n"), 1);
    log.flush(); assert_eq!(vol.writes(), w0 + 1);                           // nothing pending: no write, no duplicates
    klog_at!(log, Fac::Disk, Level::Debug, "debug entry");                   // stored (disk is at debug) but below the file threshold
    log.flush();
    assert!(!vol.content("var/log/nova.log").unwrap().contains("debug entry"));
    log.set_level(Target::File, Some(Level::Debug));
    klog_at!(log, Fac::Disk, Level::Debug, "debug entry two");
    log.flush();
    assert!(vol.content("var/log/nova.log").unwrap().contains("debug entry two"));
    log.set_level(Target::File, Some(Level::Info));
    let w1 = vol.writes();
    klog_at!(log, Fac::App, Level::Error, "an error is written at once");    // errors flush immediately
    assert!(vol.writes() == w1 + 1 && vol.content("var/log/nova.log").unwrap().contains("an error is written at once"));
    log.enter_callback(); let w1 = vol.writes();
    klog_at!(log, Fac::App, Level::Critical, "from a firmware callback");    // ... but never from inside a callback
    assert_eq!(vol.writes(), w1);
    log.leave_callback(); log.flush();
    assert!(vol.content("var/log/nova.log").unwrap().contains("from a firmware callback"));

    // a failing disk: one error entry, no recursion, no retry storm, nothing lost once it recovers
    vol.0.fail_write.set(true); let w1 = vol.writes();
    klog_at!(log, Fac::App, Level::Error, "disk is about to fail");          // flush at once -> write fails -> error entry about it
    assert!(vol.writes() == w1 + 1 && file.failed());
    klog_at!(log, Fac::App, Level::Error, "second error while failed"); log.flush(); log.flush();
    assert_eq!(vol.writes(), w1 + 1);                                        // the sink stays off: no write attempts
    let mut e = [Entry::EMPTY; 256];
    let (n, _) = log.read(log.oldest(), &mut e);
    assert_eq!(e[..n].iter().filter(|x| x.text().contains("file logging off")).count(), 1);   // exactly one entry reports it
    vol.0.fail_write.set(false);
    let saved = file.save(log, vol);                                         // `log save` retries
    assert!(saved >= 2 && !file.failed());
    let l = vol.content("var/log/nova.log").unwrap();
    assert!(count(&l, "disk is about to fail") == 1 && count(&l, "second error while failed") == 1 && l.contains("file logging off"));
    assert_eq!(file.save(log, vol), 0);                                      // nothing new

    // an unwritable volume: open fails once, error entry, file sink off
    vol.0.fail_open.set(true); klog_at!(log, Fac::App, Level::Error, "no volume"); vol.0.fail_open.set(false);
    assert!(file.failed());
    assert!(file.save(log, vol) >= 1 && !file.failed());

    // entries overwritten before they reached the disk are reported as lost
    for i in 0..SLOTS + 50 { klog_at!(log, Fac::Disk, Level::Info, "burst {}", i); }
    log.flush();
    let l = vol.content("var/log/nova.log").unwrap();
    assert!(l.contains("log entries lost before they were written") && l.contains("burst 1073\n") && !l.contains("burst 10\n"));
}

/// size limit: the log is rotated into nova.log.1
fn rotation_tests(t: &T) {
    let before = t.vol.content("var/log/nova.log").unwrap().len();
    let long_msg = "x".repeat(100);
    for round in 0..40 {
        for i in 0..80 { klog_at!(t.log, Fac::App, Level::Warning, "{} {}", long_msg, round * 80 + i); }
        t.log.flush();
    }
    let now = t.vol.content("var/log/nova.log").unwrap().len();
    let old = t.vol.content("var/log/nova.log.1").map_or(0, |s| s.len());
    assert!(old > before && now < 200_000 + 20_000);                          // the big file moved to .1, a fresh one carries on
    assert!(t.vol.content("var/log/nova.log").unwrap().contains("3199\n"));          // the newest entry is in the new file
}

/// nova.ini written through `log save-config` (the C test went through the RAM store; here the volume is the store)
fn config_tests(t: &T) {
    let (log, file, vol) = (t.log, t.file, t.vol);
    log.set_all(Level::Info); log.set_level(Target::File, Some(Level::Info));
    log.set_level(Target::Fac(Fac::Input), Some(Level::Verbose)); log.set_level(Target::Default, Some(Level::Error));
    let old = vol.content("etc/nova.ini").unwrap();
    vol.put("etc/nova.ini", &format!("{}sound=off\n", old));
    assert!(file.save_config(log, vol));
    let ini = vol.content("etc/nova.ini").unwrap();
    assert!(ini.contains("theme=blue\n") && ini.contains("sound=off\n") && ini.contains("loglevel=error\n") && ini.contains("log.input=verbose\n"));
    assert!(count(&ini, "loglevel=") == 1 && count(&ini, "log.disk=") == 0);
    log.set_all(Level::Info);
    assert!(file.save_config(log, vol) && !vol.content("etc/nova.ini").unwrap().contains("loglevel"));
}

fn command_tests(t: &T) -> String {
    let (log, file) = (t.log, t.file);
    let mut io = TestIo::new();
    io.out.push_str("=== the log command ===\n");
    NOW.with(|n| n.set(0));
    log.init(Some(clock));
    t.init_file(); log.clear();                                             // the sink is live: `log save` below writes for real
    klog_at!(log, Fac::Kernel, Level::Info, "Nova starting");
    klog_at!(log, Fac::Disk, Level::Info, "volume loaded: 41 files");
    klog_at!(log, Fac::Disk, Level::Warning, "rescan found nothing");
    klog_at!(log, Fac::Exec, Level::Error, "cannot start /apps/broken.efi");
    klog_at!(log, Fac::Gui, Level::Debug, "dropped (gui is at info)");
    klog_at!(log, Fac::App, Level::Critical, "assertion failed in app");
    klog_at!(log, Fac::Input, Level::Info, "USB tablet found");
    for l in ["log", "log -n 2", "log -l warning", "log -f disk", "log -f DISK -l info -n 1", "log -f nosuch", "log -l loud", "log -x", "log level",
              "log level disk debug", "log level gui verbose"] { t.run(&mut io, l); }
    klog_at!(log, Fac::Disk, Level::Debug, "per-facility debug now visible");
    klog_at!(log, Fac::Gui, Level::Verbose, "gui verbose");
    for l in ["log -l debug -n 3", "log level nosuch info", "log level disk loud", "log level disk", "log level file warning", "dmesg -n 1 -f gui",
              "log level all warning", "log level", "log stats"] { t.run(&mut io, l); }
    io.out.push_str("-- tail: shows the last entries, then follows --\n");
    io.polls_before_key = 2;
    t.run(&mut io, "log tail -n 2");
    io.out.push_str(&format!("({} sleeps while following)\n", io.sleeps));
    for l in ["log -c", "log", "log stats"] { t.run(&mut io, l); }
    klog_at!(log, Fac::App, Level::Warning, "a warning to save");
    t.run(&mut io, "log save");
    t.run(&mut io, "log save-config");
    assert!(!file.failed());
    io.out
}

#[test]
fn log_sink_ini_and_command() {
    let t = T::new();
    sink_tests(&t);
    rotation_tests(&t);
    config_tests(&t);
    let out = command_tests(&t);
    let expected = include_str!("../../tests/cases/log.expected");
    assert_eq!(out, expected, "`log` output differs from tests/cases/log.expected");
    let _ = logfile::LOG_MAX;
}
