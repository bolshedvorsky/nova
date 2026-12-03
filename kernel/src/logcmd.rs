//! The `log` command (alias `dmesg`): the shell's window onto the kernel log (port of src/kernel/logcmd.c; same options,
//! same output, checked against tests/cases/log.expected by `tests/log.rs`).
//!
//!   log [-n N] [-l level] [-f facility]   show the last N entries (default 20; everything when the output is captured)
//!   log -c                                clear the buffer
//!   log level                             show the thresholds
//!   log level <facility|all|default|file> <level>      change one (all = default + clear every override)
//!   log tail                              show the latest entries, then follow new ones until a key is pressed
//!   log save | save-config                write /var/log/nova.log now | write the thresholds into nova.ini
//!   log stats                             buffer fill, lost entries, file state
use crate::io::Io;
use crate::klog::{self, Entry, Fac, Klog, Level, Target, FAC_COUNT, SLOTS};
use crate::logfile::{Logfile, Volume};
use crate::global::Global;
use crate::store::Store;
use crate::{klog_at, out};
use alloc::string::String;

const SHOW_DEFAULT: usize = 20;
const BATCH: usize = 16;
const USAGE: &str = "usage: log [-n N] [-l level] [-f facility] | -c | tail | level [facility level] | save | save-config | stats\n";

/// Everything the command works on (the kernel passes its globals, tests pass fakes).
pub struct LogEnv<'a> { pub log: &'a Klog, pub file: &'a Logfile, pub vol: &'a dyn Volume }

fn level_color(l: u8) -> u8 {
    match l { 0 => 0x4F, 1 => 0x0C, 2 => 0x0E, 4 => 0x0B, 5 => 0x08, _ => 0 }
}

fn print_entry(io: &mut dyn Io, e: &Entry) {
    let c = level_color(e.lvl);
    if c != 0 { io.set_color(c); }
    io.write_str(&klog::line_string(e));
    if c != 0 { io.reset_color(); }
    io.write_str("\n");
}

struct Filter { n: usize, minlvl: u8, fac: Option<Fac> }
impl Filter { fn wanted(&self, e: &Entry) -> bool { e.lvl <= self.minlvl && self.fac.is_none_or(|f| e.fac == f as u8) } }

/// The last `f.n` entries that pass the filter, oldest first. Two passes keep the buffer off the stack.
fn show(env: &LogEnv, io: &mut dyn Io, f: &Filter) {
    let mut e = [Entry::EMPTY; BATCH];
    let mut matched = 0usize;
    let mut cur = env.log.oldest();
    while cur < env.log.total() {
        let (got, next) = env.log.read(cur, &mut e);
        matched += e[..got].iter().filter(|x| f.wanted(x)).count();
        cur = next;
    }
    let mut skip = matched.saturating_sub(f.n);
    cur = env.log.oldest();
    while cur < env.log.total() {
        let (got, next) = env.log.read(cur, &mut e);
        for x in e[..got].iter().filter(|x| f.wanted(x)) { if skip > 0 { skip -= 1; } else { print_entry(io, x); } }
        cur = next;
    }
    if matched == 0 { io.write_str("(no log entries match)\n"); }
}

fn tail(env: &LogEnv, io: &mut dyn Io, f: &Filter) {
    show(env, io, f);
    io.write_str("-- following the log; press a key to stop --\n");
    let mut cur = env.log.total();
    let mut e = [Entry::EMPTY; BATCH];
    loop {
        while cur < env.log.total() {
            let (got, next) = env.log.read(cur, &mut e);
            for x in e[..got].iter().filter(|x| f.wanted(x)) { print_entry(io, x); }
            cur = next;
        }
        if io.key_poll().is_some() { break; }
        io.sleep_ms(50);
    }
}

fn levels(env: &LogEnv, io: &mut dyn Io) {
    out!(io, "Log thresholds: an entry is kept when its level is at or below the threshold\n(critical error warning info debug verbose).\n");
    out!(io, "  {:<8} {}\n", "default", env.log.level(Target::Default).name());
    for i in 0..FAC_COUNT {
        let f = Fac::from_index(i).unwrap();
        out!(io, "  {:<8} {}{}\n", f.name(), env.log.level(Target::Fac(f)).name(), if env.log.override_of(f).is_some() { "  (set)" } else { "" });
    }
    out!(io, "  {:<8} {:<8} (written to /var/log/nova.log)\n", "file", env.log.level(Target::File).name());
    out!(io, "Change: log level <facility|all|default|file> <level>;  log save-config keeps it in /etc/nova.ini.\n");
}

fn set_level(env: &LogEnv, io: &mut dyn Io, name: &str, lvl: &str) {
    let Some(l) = Level::parse(lvl) else { out!(io, "unknown level \"{}\" (critical, error, warning, info, debug, verbose)\n", lvl); return };
    if name == "all" { env.log.set_all(l); }
    else if name == "default" { env.log.set_level(Target::Default, Some(l)); }
    else if name == "file" { env.log.set_level(Target::File, Some(l)); }
    else {
        let Some(f) = Fac::from_name(name) else {
            out!(io, "unknown facility \"{}\"; try ", name);
            for i in 0..FAC_COUNT { out!(io, "{}{}", if i > 0 { ", " } else { "" }, klog::FAC_NAMES[i]); }
            out!(io, ", all\n");
            return;
        };
        env.log.set_level(Target::Fac(f), Some(l));
    }
    klog_at!(env.log, Fac::Shell, Level::Info, "log level {} = {}", name, l.name());
    out!(io, "{} = {}\n", name, l.name());
}

fn stats(env: &LogEnv, io: &mut dyn Io) {
    let held = env.log.total() - env.log.oldest();
    out!(io, "{} of {} entries in the buffer, {} written since boot, {} lost (overwritten or refused)\n", held, SLOTS, env.log.total(), env.log.dropped());
    out!(io, "file /var/log/nova.log: {}, threshold {}\n", if env.file.failed() { "OFF after a write error (log save retries)" } else { "on" }, env.log.level(Target::File).name());
}

/// Run `log <args>`.
pub fn run(env: &LogEnv, io: &mut dyn Io, args: &str) {
    let mut words = args.split_whitespace();
    let first = words.clone().next().unwrap_or("");
    let mut f = Filter { n: if io.capturing() { usize::MAX } else { SHOW_DEFAULT }, minlvl: Level::Verbose as u8, fac: None };
    match first {
        "level" => {
            words.next();
            let (a, b) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
            if a.is_empty() { levels(env, io); } else if b.is_empty() { io.write_str("usage: log level <facility|all|default|file> <level>\n"); } else { set_level(env, io, a, b); }
            return;
        }
        "save" => {
            let n = env.file.save(env.log, env.vol);
            if n < 0 { io.write_str("could not write /var/log/nova.log (no writable disk, or a write error)\n"); } else { out!(io, "{} new entries written to /var/log/nova.log\n", n); }
            return;
        }
        "save-config" => { io.write_str(if env.file.save_config(env.log, env.vol) { "log settings saved in /etc/nova.ini\n" } else { "could not write /etc/nova.ini\n" }); return; }
        "stats" => { stats(env, io); return; }
        _ => {}
    }
    let (mut do_tail, mut n_given) = (false, false);
    while let Some(w) = words.next() {
        match w {
            "tail" => do_tail = true,
            "-c" => { env.log.clear(); io.write_str("log cleared\n"); return; }
            "-n" => match words.next().and_then(|v| v.parse::<usize>().ok()).filter(|&v| v <= 100_000) {
                Some(v) => { f.n = v; n_given = true; }
                None => { io.write_str("usage: log -n <count>\n"); return; }
            },
            "-l" => {
                let v = words.next().unwrap_or("");
                match Level::parse(v) { Some(l) => f.minlvl = l as u8, None => { out!(io, "unknown level \"{}\"\n", v); return; } }
            }
            "-f" => {
                let v = words.next().unwrap_or("");
                match Fac::from_name(v) { Some(x) => f.fac = Some(x), None => { out!(io, "unknown facility \"{}\"\n", v); return; } }
            }
            _ => { io.write_str(USAGE); return; }
        }
    }
    if do_tail && !n_given { f.n = 10; }
    if do_tail { tail(env, io, &f); } else { show(env, io, &f); }
}

/// `run` for the kernel: `save` and `save-config` write to the disk past the file store, so queued writes go out first
/// and the store re-reads the disk afterwards.
pub fn run_with_store(env: &LogEnv, io: &mut dyn Io, args: &str, store: &Global<Store>) {
    let writes = matches!(args.split_whitespace().next(), Some("save" | "save-config"));
    if writes { store.with(|s| s.sync()); }
    run(env, io, args);
    if writes { store.with(|s| s.rescan()); }
}

/// The registry entries (`log`, `dmesg`) acting on the kernel's globals.
pub fn register() {
    use crate::cmd::{register_all, Command, Cx};
    fn c_log(cx: &mut Cx, args: &str) {
        let env = LogEnv { log: klog::global(), file: crate::logfile::global(), vol: crate::platform::system_volume() };
        run_with_store(&env, cx.io, args, &crate::store::STORE);
    }
    register_all("log", &[
        Command { name: "log", group: Some("System"), usage: "log [-n N] [-l lvl] [-f fac] | tail | level | save", help: "kernel log: show, filter, follow, thresholds, save to /var/log/nova.log", run: c_log },
        Command { name: "dmesg", group: None, usage: "", help: "", run: c_log },
    ]);
}

#[allow(dead_code)]
fn _unused(_: String) {}
